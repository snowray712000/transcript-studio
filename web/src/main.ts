import './style.css';

import { initBrowse } from './browse';
import { setupDrop } from './drop';
import { checkUpdate, loadVersion, refreshAuth, setupChangelog, setupHelp, setupLogin, setupUpdate, showLogin } from './shell';
import { hasTranscript, loadState, setupTranscript } from './transcript';

setupHelp();
// 登入逾時後重新登入時，畫面上已有逐字稿（可能含未存的修改）就不要重載
setupLogin(() => {
  if (!hasTranscript()) void loadState(showLogin).then(() => initBrowse(!hasTranscript()));
  else void initBrowse(false);
});
setupUpdate();
setupChangelog();
setupTranscript(showLogin);
setupDrop();
void loadVersion();
void refreshAuth()
  .then(() => loadState(showLogin))
  .then(() => initBrowse(!hasTranscript())) // 有 --dir 又還沒開檔：直接讓人選
  .then(() => checkUpdate(false)); // 靜默檢查；有新版按鈕變綠
