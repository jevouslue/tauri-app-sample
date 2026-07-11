use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;
use walkdir::WalkDir;

// Electronでのグローバル変数の代わりに、TauriのState（スレッドセーフな共有メモリ）を使用します
#[derive(Default)]
struct AppState {
    selected_folder_path: Mutex<String>,
    files: Mutex<Vec<String>>,
}

// 1. フォルダ選択ダイアログを開く
#[tauri::command]
async fn select_folder(app: AppHandle, state: State<'_, AppState>) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();

    // ダイアログプラグインをメインスレッドで呼び出す
    app.dialog().file().pick_folder(move |folder_path| {
        let _ = tx.send(folder_path.map(|p| p.to_string()));
    });

    let selected = rx.recv().map_err(|e| e.to_string())?;

    if let Some(ref path) = selected {
        let mut selected_path_lock = state.selected_folder_path.lock().unwrap();
        *selected_path_lock = path.clone();
    }

    Ok(selected)
}

// 2. 対象のSQLファイルを再帰的に取得する
#[tauri::command]
async fn get_target_files(dir_path: String, state: State<'_, AppState>) -> Result<Vec<String>, String> {
    let path = Path::new(&dir_path);
    if !path.exists() || !path.is_dir() {
        return Ok(vec![]);
    }

    let mut sql_files = Vec::new();

    // walkdirを使って再帰的にファイルを検索（node_modulesやdistを除外）
    for entry in WalkDir::new(path).into_iter().filter_map(|e| e.ok()) {
        let p = entry.path();
        if p.is_file() && p.extension().map_or(false, |ext| ext == "sql") {
            let path_str = p.to_string_lossy().into_owned();

            // 簡易的な除外処理
            if !path_str.contains("node_modules") && !path_str.contains("dist") {
                sql_files.push(path_str);
            }
        }
    }

    let mut files_lock = state.files.lock().unwrap();
    *files_lock = sql_files.clone();

    Ok(sql_files)
}

// 3. メインの処理を実行（CSV作成と進捗通知）
#[tauri::command]
async fn start_process(
    app: AppHandle,
    target_folder: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if target_folder.is_empty() {
        return Ok(());
    }

    let files = {
        let files_lock = state.files.lock().unwrap();
        files_lock.clone()
    };

    let folder_path = Path::new(&target_folder);
    let csv_path = folder_path.join("result.csv");

    // UTF-8のBOM
    let bom = b"\xEF\xBB\xBF";
    let mut file = File::create(&csv_path).map_err(|e| e.to_string())?;
    file.write_all(bom).map_err(|e| e.to_string())?;
    file.write_all(b"\x90\xe5\xaf\xbe\xe3\x83\x95\xe3\x82\xa1\xe3\x82\xa4\xe3\x83\xab\xe3\x83\x95\xe3\x83\xab\xe3\x83\x95\xe3\x82\xa9\xe3\x83\xab\xe3\x83\x80\xe3\x83\xbc\xe3\x83\x91\xe3\x82\xb9,\xe7\x9b\xb8\xe5\xaf\xbe\xe3\x83\x95\xe3\x82\xa1\xe3\x82\xa4\xe3\x83\xab\xe3\x83\x95\xe3\x82\xa9\xe3\x83\xab\xe3\x83\x80\xe3\x83\xbc\xe3\x83\x91\xe3\x82\xb9,\xe3\x82\xb5\xe3\x82\xa4\xe3\x82\xba\n") // "絶対パス,相対パス,サイズ\n"
        .map_err(|e| e.to_string())?;

    let total_num = files.len();

    for (index, file_path_str) in files.iter().enumerate() {
        let file_path = Path::new(file_path_str);

        // 相対パスの計算
        let relative_path = file_path
            .strip_prefix(folder_path)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| file_path_str.clone());

        let file_name = file_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();

        // フロントエンドに進捗をイベント送信 (Electronの event.reply に相当)
        #[derive(serde::Serialize, Clone)]
        #[serde(rename_all = "camelCase")]
        struct ProgressPayload {
            done_num: usize,
            total_num: usize,
            file_path: String,
        }
        app.emit(
            "progress",
            ProgressPayload {
                done_num: index,
                total_num,
                file_path: file_name,
            },
        ).unwrap();

        // ファイルサイズ取得と書き込み
        let file_size = fs::metadata(file_path)
            .map(|m| m.len())
            .unwrap_or(0);

        let row = format!("{},{},{}\n", file_path_str, relative_path, file_size);
        file.write_all(row.as_bytes()).map_err(|e| e.to_string())?;
    }

    // 完了イベント送信
    #[derive(serde::Serialize, Clone)]
    #[serde(rename_all = "camelCase")]
    struct CompletePayload {
        csv_path: String,
    }
    app.emit(
        "complete",
        CompletePayload {
            csv_path: csv_path.to_string_lossy().into_owned(),
        },
    ).unwrap();

    Ok(())
}

// 4. エクスプローラーでファイル（の親フォルダ）を表示
#[tauri::command]
fn open_in_explorer(path: String) {
    let p = Path::new(&path);
    if let Some(parent) = p.parent() {
        let _ = open::that(parent);
    }
}

// 5. ファイルを開く
#[tauri::command]
fn open_file(path: String) {
    let _ = open::that(path);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init()) // ダイアログプラグインを初期化
        .manage(AppState::default())       // 状態管理を登録
        .invoke_handler(tauri::generate_handler![
            select_folder,
            get_target_files,
            start_process,
            open_in_explorer,
            open_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}