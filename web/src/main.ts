import './style.css';

import { setupDrop } from './drop';
import { checkUpdate, loadVersion, refreshAuth, setupChangelog, setupHelp, setupLogin, setupUpdate, showLogin } from './shell';
import { hasTranscript, loadState, setupTranscript } from './transcript';

setupHelp();
// 登入逾時後重新登入時，畫面上已有逐字稿（可能含未存的修改）就不要重載
setupLogin(() => {
  if (!hasTranscript()) void loadState(showLogin);
});
setupUpdate();
setupChangelog();
setupTranscript(showLogin);
setupDrop();
void loadVersion();
void refreshAuth()
  .then(() => loadState(showLogin))
  .then(() => checkUpdate(false)); // 靜默檢查；有新版按鈕變綠
