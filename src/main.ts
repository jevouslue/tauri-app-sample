import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

let generatedCsvPath = ''

// DOM要素の取得
const inputPath = document.getElementById('input-path') as HTMLInputElement
const btnSelect = document.getElementById('btn-select') as HTMLButtonElement
const btnStart = document.getElementById('btn-start') as HTMLButtonElement

const actionArea = document.getElementById('action-area') as HTMLDivElement
const progressArea = document.getElementById('progress-area') as HTMLDivElement
const completeArea = document.getElementById('complete-area') as HTMLDivElement

const progressBar = document.getElementById('progress-bar') as HTMLProgressElement
const progressText = document.getElementById('progress-text') as HTMLSpanElement
const progressingFile = document.getElementById('progressing-file') as HTMLSpanElement
const csvLink = document.getElementById('csv-link') as HTMLAnchorElement
const csvFolderLink = document.getElementById('csv-folder-link') as HTMLAnchorElement

/**
 * 各種UIの表示状態初期化
 */
function resetUI(): void {
  actionArea.style.display = 'block'
  progressArea.style.display = 'none'
  completeArea.style.display = 'none'

  progressBar.value = 0
  progressText.textContent = '0%'
  generatedCsvPath = ''

  btnSelect.disabled = false
  inputPath.disabled = false
}

/**
 * 入力値の状態に応じて実行ボタンの活性/非活性を切り替え
 */
async function toggleStartButton(): Promise<void> {
  btnStart.disabled = true
  btnStart.textContent = 'パスを指定してください'

  const dirPath = inputPath.value.trim()
  if (dirPath !== '') {
    // Rust側の `get_target_files` コマンドを呼び出し
    const targetFiles = await invoke<string[]>('get_target_files', { dirPath })
    if (targetFiles.length === 0) {
      btnStart.textContent = `対象のファイルが見つかりません`
      return
    }
    btnStart.disabled = false
    btnStart.textContent = `${targetFiles.length}ファイルを処理`
  }
}

/**
 * テキストボックス入力時のイベントリスナー
 */
inputPath.addEventListener('input', async () => {
  resetUI()
  await toggleStartButton()
})

/**
 * フォルダ参照ボタンクリック時のイベントリスナー
 */
btnSelect.addEventListener('click', async () => {
  resetUI()

  // Rust側の `select_folder` コマンドを呼び出し（ダイアログ表示用）
  const selectedPaths = await invoke<string | null>('select_folder')
  if (selectedPaths) {
    inputPath.value = selectedPaths
  }
  await toggleStartButton()
})

/**
 * 実行ボタンクリック時のイベントリスナー
 */
btnStart.addEventListener('click', () => {
  const targetFolder = inputPath.value.trim()
  if (!targetFolder) return

  resetUI()
  btnSelect.disabled = true
  inputPath.disabled = true

  actionArea.style.display = 'none'
  progressArea.style.display = 'block'

  // Rust側の `start_process` コマンドを呼び出し
  invoke('start_process', { targetFolder })
})

/**
 * 進捗の更新時のイベントリスナー（Tauriのイベントシステムを利用）
 */
interface ProgressPayload {
  doneNum: number
  totalNum: number
  filePath: string
}
listen<ProgressPayload>('progress', (event) => {
  const { doneNum, totalNum, filePath } = event.payload
  const value = Math.floor((doneNum / totalNum) * 100)
  progressBar.value = value
  progressText.textContent = `${doneNum} / ${totalNum} (${value}%)`
  progressingFile.textContent = filePath
})

/**
 * 完了時のイベントリスナー
 */
interface CompletePayload {
  csvPath: string
}
listen<CompletePayload>('complete', (event) => {
  generatedCsvPath = event.payload.csvPath

  btnSelect.disabled = false
  inputPath.disabled = false

  actionArea.style.display = 'none'
  progressArea.style.display = 'none'
  completeArea.style.display = 'block'
})

/**
 * リンククリック時のイベントリスナー
 */
csvLink.addEventListener('click', () => {
  if (generatedCsvPath) {
    invoke('open_file', { path: generatedCsvPath })
  }
})

/**
 * フォルダリンククリック時のイベントリスナー
 */
csvFolderLink.addEventListener('click', () => {
  if (generatedCsvPath) {
    invoke('open_in_explorer', { path: generatedCsvPath })
  }
})