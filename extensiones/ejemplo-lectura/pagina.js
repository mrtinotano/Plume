// Dentro de cada página: cuenta las palabras de los párrafos y enseña una etiqueta. Sus variables no las ve la página.
const words = [...document.querySelectorAll('p')].reduce((n, p) => n + p.textContent.split(/\s+/).filter(Boolean).length, 0);
if (words > 200) {
  const minutes = Math.max(1, Math.round(words / 220)), tag = document.createElement('div');
  tag.id = 'lectura-ejemplo'; tag.textContent = chrome.i18n.getMessage('resumen', [minutes, words.toLocaleString('es')]);
  tag.addEventListener('click', () => tag.remove()); document.body.append(tag);
  chrome.runtime.sendMessage({ minutes, title: document.title }).then(({ visits }) => { tag.textContent += ', ' + chrome.i18n.getMessage('veces', visits); });
}
