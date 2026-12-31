document.getElementById('title').textContent = chrome.i18n.getMessage('nombre');
const show = list => {
  const ul = document.getElementById('list'); ul.textContent = list.length ? '' : chrome.i18n.getMessage('vacia');
  for (const a of list) { const li = document.createElement('li'), link = document.createElement('a'), note = document.createElement('small'); link.href = a.url; link.textContent = a.title; note.textContent = ` ${a.minutes} min, ${chrome.i18n.getMessage('veces', a.visits)}`; li.append(link, note); ul.append(li); }
};
chrome.storage.local.get({ list: [] }).then(o => show(o.list));
chrome.storage.onChanged.addListener(c => { if (c.list) show(c.list.newValue ?? []); });
