// As some extensions do when they are added: reload WhatsApp, here while it is
// still on its way. That leaves a blank page unless Zeph opens it again.
chrome.runtime.onInstalled.addListener(() => {
  chrome.tabs.query({ url: "https://web.whatsapp.com/*" }, (tabs) => {
    for (const tab of tabs) chrome.tabs.reload(tab.id);
  });
});
