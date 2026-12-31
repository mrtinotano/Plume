// Guion de fondo: apunta los últimos artículos. Se duerme solo; lo que tiene que durar va a `storage`.
chrome.runtime.onMessage.addListener((message, sender, answer) => {
  (async () => {
    const { list } = await chrome.storage.local.get({ list: [] }), url = sender.url.split('#')[0], old = list.find(a => a.url === url), visits = (old?.visits ?? 0) + 1;
    await chrome.storage.local.set({ list: [{ url, title: message.title, minutes: message.minutes, visits }, ...list.filter(a => a.url !== url)].slice(0, 50) });
    answer({ visits });
  })();
  return true;
});
