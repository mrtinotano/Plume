// `chrome` y `browser` para las extensiones. `N` son las funciones del motor; `W`, su ventana; `I`, los datos de la extensión, y `H`, lo que llama el motor.
// Las páginas no tienen nada de esto. Lo que cada extensión puede pedir lo decide la aplicación (`app/ext_api.rs`), no este archivo.
(function (N, W, I, H) {
'use strict';
const { parse, stringify } = JSON, U = undefined, { assign, freeze, fromEntries, entries, keys } = Object, isArr = Array.isArray, str = String;
const wait = new Map, all = {}, seen = new Set, root = `chrome-extension://${I.host}/`, NONE = 'Could not establish connection. Receiving end does not exist.'; let lastError;
const ask = (op, ...a) => new Promise((ok, no) => { wait.set(N.ask(op, a), { ok, no }); });
// Cada función vale con promesa o con una función al final, como en Chrome y en Firefox.
const both = o => fromEntries(entries(o).map(([k, f]) => [k, { [k](...a) {
  while (a.length && a.at(-1) === U) a.pop(); const cb = typeof a.at(-1) === 'function' ? a.pop() : null, p = (async () => f(...a))(); if (!cb) return p;
  p.then(v => { cb(v); }, e => { lastError = { message: e?.message ?? str(e) }; try { cb(); } finally { lastError = U; } });
} }[k]]));
const bell = (l, f) => freeze({ addListener(g) { if (typeof g !== 'function') throw new TypeError('Invalid listener'); if (!l.includes(g)) l.push(g); f?.(); }, removeListener(g) { const i = l.indexOf(g); if (i >= 0) l.splice(i, 1); }, hasListener: g => l.includes(g), hasListeners: () => l.length > 0 });
const hear = name => { if (!seen.has(name)) { seen.add(name); N.ask('listen', [name]); } }, event = name => bell(all[name] = [], () => hear(name)), ring = (l, ...a) => { for (const f of [...l]) try { f(...a); } catch (e) { N.report(e); } }, kit = {};
const list = v => v == null ? [] : isArr(v) ? v : [v], json = v => stringify(v) ?? 'null';

H.reply = (s, id, bad) => { const w = wait.get(id); if (!w) return; wait.delete(id); if (bad) w.no(new Error(s)); else w.ok(s === '' ? U : parse(s)); };
// Avisos. Los que empiezan por # no son para la extensión: las conexiones abiertas y los permisos nuevos.
const ports = new Map; let made = 0;
const plug = (key, name, sender) => { const m = [], d = [], P = { name, sender, onMessage: bell(m), onDisconnect: bell(d), postMessage(v) { if (!ports.has(key)) throw new Error('Attempting to use a disconnected port object'); N.ask('post', [key, json(v)]); }, disconnect() { if (ports.delete(key)) N.ask('unplug', [key]); } }; ports.set(key, { P, m, d }); return P; };
const dial = (o, tab = '') => { const key = `o${++made}`, name = str(o?.name ?? ''), P = plug(key, name); N.ask('port', [key, name, tab]); return P; };
H.happen = (name, s) => {
  const a = parse(s); if (name === '#net') return kit.net(...a); if (name === 'runtime.onConnect') return ring(all[name] ?? [], plug(...a)); if (name === '#grant') { for (const p of a[0]) if (!has(p)) { I.perms.push(p); kit[p]?.(); } return; }
  if (name[0] !== '#') { for (const f of [...all[name] ?? []]) try { f(...parse(s)); } catch (e) { N.report(e); } return; }
  const p = ports.get(a[0]); if (!p) return; if (name === '#post') return ring(p.m, a[1], p.P); ports.delete(a[0]); if (a[1]) lastError = p.P.error = { message: a[1] }; ring(p.d, p.P); lastError = U;
};
// Un mensaje de otra parte de la extensión. Siempre se contesta algo, aunque sea que aquí no lo atiende nadie.
H.msg = (s, from, id) => {
  const l = [...all['runtime.onMessage'] ?? []]; let done = false, open = 0; const end = (k, v = '') => { if (!done) { done = true; N.ask('answer', [id, k, v]); } }, send = v => end('ok', v === U ? '' : json(v)), shut = () => { if (!--open) end('none'); };
  if (!l.length) return end('absent'); open++;
  for (const f of l) { let r; try { r = f(parse(s), parse(from), send); } catch (e) { N.report(e); continue; } if (r === true) open++; else if (typeof r?.then === 'function') { open++; r.then(v => v === U ? shut() : send(v), e => end('err', e?.message ?? str(e))); } } shut();
};

// ---------- lo que tienen todas, también dentro de las páginas ----------
let man; const manifest = () => parse(I.manifest), has = p => I.perms.includes(p);
const own = a => { if (a.length > 1 && typeof a[0] === 'string' && /^[a-p]{32}$/.test(a[0]) && a.shift() !== I.host) throw new Error(NONE); return a[0]; };
const runtime = { id: I.host, getURL: p => root + str(p).replace(/^\//, ''), getManifest: manifest, get lastError() { return lastError; },
  onMessage: event('runtime.onMessage'), onConnect: event('runtime.onConnect'), connect(...a) { return dial(typeof own(a) === 'string' ? {} : own(a)); }, ...both({ sendMessage(...a) { return ask('send', json(own(a))); } }) };
// Textos en el idioma de la persona o, si faltan, en el de la extensión.
let texts; const words = () => texts ??= ['es', 'es_ES', I.lang].filter(Boolean).map(l => { try { return fromEntries(entries(parse(N.file(`_locales/${l}/messages.json`) ?? '{}')).map(([k, v]) => [k.toLowerCase(), v])); } catch { return {}; } });
const i18n = { getUILanguage: () => navigator.language, getMessage(k, subs) {
  k = str(k).toLowerCase(); const at = { '@@extension_id': I.host, '@@ui_locale': 'es_ES', '@@bidi_dir': 'ltr', '@@bidi_reversed_dir': 'rtl', '@@bidi_start_edge': 'left', '@@bidi_end_edge': 'right' }[k]; if (at) return at;
  const m = words().find(w => w[k])?.[k]; if (!m) return ''; subs = list(subs).map(str); const fill = s => s.replace(/\$(\$|\d)/g, (_, c) => c === '$' ? '$' : subs[c - 1] ?? ''), ph = fromEntries(entries(m.placeholders ?? {}).map(([n, v]) => [n.toLowerCase(), v.content]));
  return m.message.replace(/\$(\w+)\$|\$(\$|\d)/g, (a, n, c) => n ? n.toLowerCase() in ph ? fill(ph[n.toLowerCase()]) : a : fill('$' + c));
}, ...both({ getAcceptLanguages: () => [...navigator.languages] }) };
const inner = v => both({ x: () => v }).x, api = { runtime, i18n, extension: { getURL: p => runtime.getURL(p), inIncognitoContext: false } };

// ---------- lo guardado ----------
kit.storage = () => {
  const changed = event('storage.onChanged'), area = where => {
    const on = event(`storage.${where}.onChanged`); return freeze({ onChanged: on, ...both({
      async get(k) { const d = typeof k === 'object' && k && !isArr(k) ? k : {}; return assign({}, d, await ask('get', where, ...k === U || k === null ? ['*'] : ['', ...isArr(k) ? k : typeof k === 'object' ? keys(k) : [k]])); },
      set(o) { if (typeof o !== 'object' || !o) throw new TypeError('Expected an object'); return ask('set', where, ...entries(o).flatMap(([k, v]) => (v = stringify(v), v === U ? [] : [k, v]))); },
      remove: k => ask('remove', where, ...list(k)), clear: () => ask('clear', where), getBytesInUse: k => ask('size', where, ...list(k)), setAccessLevel() {},
    }) });
  };
  api.storage = freeze({ local: area('local'), session: area('session'), sync: area('sync'), onChanged: changed });
};

// ---------- solo en el guion de fondo y en las páginas de la extensión ----------
if (I.page) {
  const inert = () => ({ addListener() {}, removeListener() {}, hasListener: () => false, hasListeners: () => false });
  assign(runtime, { onInstalled: event('runtime.onInstalled'), onStartup: event('runtime.onStartup'), onSuspend: inert(), onUpdateAvailable: inert(), OnInstalledReason: { INSTALL: 'install', UPDATE: 'update' }, reload() { N.ask('restart', []); }, ...both({ openOptionsPage: () => ask('options'), getPlatformInfo: () => ({ os: 'win', arch: 'x86-64' }), setUninstallURL() {} }) });
  assign(api.extension, { isAllowedFileSchemeAccess: inner(false), isAllowedIncognitoAccess: inner(false), getBackgroundPage: inner(null), getViews: () => [] });
  const num = v => { if (typeof v !== 'number') throw new TypeError('Expected a tab id'); return v; }, fits = (v, w) => list(w).some(p => new RegExp('^' + str(p).replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*') + '$').test(v ?? ''));
  let tabs = { TAB_ID_NONE: -1, ...fromEntries(['onCreated', 'onUpdated', 'onActivated', 'onRemoved'].map(k => [k, event('tabs.' + k)])), ...both({
    async query(q = {}) { const l = await ask('tabs', ...list(q.url)); return l.filter(t => ['active', 'highlighted', 'index', 'status', 'discarded', 'pinned', 'audible', 'windowId'].every(k => q[k] === U || q[k] === t[k] || (k === 'windowId' && q[k] === -2)) && (q.title === U || fits(t.title, q.title))); },
    get: id => ask('tab', num(id)), getCurrent: () => ask('tab'), create: (o = {}) => ask('open', o.url ?? '', o.active ?? true), remove: l => ask('close', ...list(l).map(num)), reload: (...a) => ask('reload', ...a.filter(v => typeof v === 'number')),
    update(...a) { const o = a.pop() ?? {}; return ask('update', a.length ? num(a[0]) : '', o.url ?? '', !!(o.active ?? o.highlighted)); }, sendMessage: (id, m) => ask('tell', num(id), json(m)),
  }) };
  // ---------- meter código y estilos en las páginas ----------
  // Una función se manda como texto: se ejecuta en la página, sin lo que la rodea aquí, y vuelve una copia de su valor.
  const body = o => { const f = o.func ?? o.function; if (f && o.files) throw new TypeError("Exactly one of 'func' and 'files' must be specified."); if (o.files) return ['file', ...o.files]; if (typeof f !== 'function') throw new TypeError("Exactly one of 'func' and 'files' must be specified."); return ['code', `(${f})(...${stringify(o.args ?? [])})`]; };
  const goal = o => { const t = o?.target; if (t?.frameIds?.length && !t.frameIds.includes(0)) throw new Error(`No frame with id ${t.frameIds[0]} in tab with id ${t.tabId}.`); return num(t?.tabId); }, sheet = o => o.files ? ['file', ...o.files] : ['code', str(o.css ?? '')], old = (a, n) => { const o = a.pop() ?? {}; return [a.length ? num(a[0]) : '', n, ...o.file ? ['file', o.file] : ['code', o.code ?? '']]; };
  kit.scripting = () => {
    const full = l => l.map(o => { if (typeof o?.id !== 'string') throw new TypeError("Missing required property 'id'."); return o; }), send = (op, l, d) => ask(op, ...full(l).flatMap(o => [o.persistAcrossSessions ?? true, o.id, stringify({ ...d, ...o })]));
    api.scripting = freeze({ ExecutionWorld: { ISOLATED: 'ISOLATED', MAIN: 'MAIN' }, StyleOrigin: { AUTHOR: 'AUTHOR', USER: 'USER' }, ...both({
      executeScript: async o => [{ frameId: 0, documentId: str(goal(o)), result: await ask('exec', goal(o), o.world ?? '', ...body(o)) }], insertCSS: o => ask('css', goal(o), 'add', ...sheet(o)), removeCSS: o => ask('css', goal(o), 'remove', ...sheet(o)),
      registerContentScripts: l => send('script-new', l, { runAt: 'document_idle', world: 'ISOLATED', allFrames: false, persistAcrossSessions: true }), updateContentScripts: l => send('script-set', l), getRegisteredContentScripts: async f => (await ask('scripts')).filter(o => !f?.ids || f.ids.includes(o.id)), unregisterContentScripts: async f => { if (!f?.ids) await ask('script-del'); else if (f.ids.length) await ask('script-del', ...f.ids); },
    }) });
  };
  if (manifest().manifest_version === 2) tabs = { ...tabs, ...both({ executeScript: async (...a) => { const [id, , ...x] = old(a); return [await ask('exec', id, '', ...x)]; }, insertCSS: (...a) => ask('css', ...old(a, 'add')), removeCSS: (...a) => ask('css', ...old(a, 'remove')) }) };
  tabs.connect = (id, o) => dial(o, num(id)); api.tabs = freeze(tabs);
  kit.alarms = () => { api.alarms = freeze({ onAlarm: event('alarms.onAlarm'), ...both({
    create(...a) { const o = typeof a.at(-1) === 'object' ? a.pop() ?? {} : {}; if (o.when !== U && o.delayInMinutes !== U) throw new Error("Cannot set both 'when' and 'delayInMinutes'."); return ask('alarm', a[0] ?? '', o.when ?? Date.now() + (o.delayInMinutes ?? o.periodInMinutes ?? 0) * 6e4, o.periodInMinutes ?? 0); },
    get: async (n = '') => (await ask('alarms')).find(a => a.name === n), getAll: () => ask('alarms'), clear: (n = '') => ask('alarm-del', n), clearAll: () => ask('alarm-del'),
  }) }); };
  // ---------- su botón en la barra ----------
  const man = manifest(), spot = man.action ?? man.browser_action ?? man.page_action;
  if (spot) {
    const say = s => str(s ?? '').replace(/^__MSG_(\w+)__$/, (_, k) => i18n.getMessage(k)), hex = v => isArr(v) ? '#' + v.slice(0, 3).map(n => (n & 255).toString(16).padStart(2, '0')).join('') : str(v), at = o => o?.tabId ?? '', same = v => v, look = (key, field, conv = same) => o => ask('look', key, at(o), ...o?.[field] == null ? [] : [conv(o[field])]), seen = (key, def) => async o => (await ask('looked', key, at(o))) ?? def();
    const rgba = s => { const m = /^#(..)(..)(..)$/.exec(s); return m ? [...m.slice(1).map(h => parseInt(h, 16)), 255] : s; }, on = v => id => ask('look', 'on', id ?? '', v), path = p => { if (typeof p === 'string') return p; const l = keys(p ?? {}).map(Number).sort((a, b) => a - b); return p?.[l.find(n => n >= 32) ?? l.at(-1)] ?? ''; };
    const button = freeze({ onClicked: event('action.onClicked'), ...both({
      setTitle: look('title', 'title', str), getTitle: seen('title', () => say(spot.default_title ?? man.name)), setBadgeText: look('text', 'text', str), getBadgeText: seen('text', () => ''), setBadgeBackgroundColor: look('color', 'color', hex), getBadgeBackgroundColor: async o => rgba(await seen('color', () => '#0b57d0')(o)), setBadgeTextColor: look('ink', 'color', hex), getBadgeTextColor: async o => rgba(await seen('ink', () => '#ffffff')(o)),
      setPopup: look('popup', 'popup', str), getPopup: async o => { const p = await seen('popup', () => spot.default_popup ?? '')(o); return p && !p.startsWith(root) ? runtime.getURL(p) : p; }, setIcon: o => o?.path ? ask('look', 'icon', at(o), path(o.path)) : U,
      enable: on('true'), disable: on('false'), show: on('true'), hide: on('false'), isEnabled: async o => (await ask('looked', 'on', typeof o === 'number' ? o : at(o))) !== 'false', openPopup: () => ask('popup'), getUserSettings: () => ({ isOnToolbar: true }),
    }) });
    for (const [k, v] of [['action', 'action'], ['browser_action', 'browserAction'], ['page_action', 'pageAction']]) if (man[k]) api[v] = button;
  }
  // ---------- menú contextual ----------
  kit.menus = kit.contextMenus = () => {
    const kinds = l => freeze(fromEntries(l.map(k => [k.toUpperCase(), k]))), clicks = new Map, tell = event('contextMenus.onClicked'), make = both({ go: (id, o) => ask('menu-new', stringify(id), o) }).go, fix = ({ onclick, parentId, id, ...o }) => stringify({ ...o, ...parentId === U ? {} : { up: stringify(parentId) } }); let auto = 0;
    const hold = (id, f) => { if (typeof f !== 'function') return; if (!clicks.size) tell.addListener((i, t) => clicks.get(i.menuItemId)?.(i, t)); clicks.set(id, f); };
    api.contextMenus = api.menus = freeze({ onClicked: tell, ACTION_MENU_TOP_LEVEL_LIMIT: 6, ItemType: kinds(['normal', 'checkbox', 'radio', 'separator']), ContextType: kinds(['all', 'page', 'frame', 'selection', 'link', 'editable', 'image', 'video', 'audio', 'launcher', 'browser_action', 'page_action', 'action']),
      create(o, cb) { const id = o?.id ?? ++auto; if (!o?.title && o?.type !== 'separator') throw new TypeError('All menu items except for separators must have a title.'); hold(id, o.onclick); make(id, fix(o), cb ?? (() => {})); return id; },
      ...both({ update: (id, o) => { hold(id, o?.onclick); return ask('menu-set', stringify(id), fix(o ?? {})); }, remove: id => { clicks.delete(id); return ask('menu-del', stringify(id)); }, removeAll: () => { clicks.clear(); return ask('menu-del'); } }) });
  };
  // ---------- avisos, cookies y permisos ----------
  kit.notifications = () => { let n = 0; api.notifications = freeze({ onPermissionLevelChanged: inert(), onShowSettings: inert(), ...fromEntries(['onClicked', 'onClosed', 'onButtonClicked'].map(k => [k, event('notifications.' + k)])), ...both({
    create: async (...a) => { const o = a.pop() ?? {}, id = str(a[0] || `n${Date.now()}-${++n}`); await ask('card', id, stringify(o)); return id; }, update: (id, o) => ask('card-set', id, stringify(o)), clear: id => ask('card-del', id), getAll: () => ask('cards'), getPermissionLevel: () => 'granted',
  }) }); };
  kit.cookies = () => { const all = o => ask('cookies', stringify(o ?? {})); api.cookies = freeze({ onChanged: event('cookies.onChanged'), SameSiteStatus: { UNSPECIFIED: 'unspecified', LAX: 'lax', STRICT: 'strict', NO_RESTRICTION: 'no_restriction' }, ...both({
    get: async o => { if (!o?.url || o.name === U) throw new TypeError("Missing required property 'url'."); return (await all({ url: o.url, name: str(o.name) }))[0] ?? null; }, getAll: all, set: o => ask('cookie-set', stringify({ ...o, name: str(o?.name ?? ''), value: str(o?.value ?? '') })), remove: o => ask('cookie-del', stringify(o)), getAllCookieStores: async () => [{ id: '0', tabIds: (await ask('tabs')).map(t => t.id) }],
  }) }); };
  const wants = o => [...o?.permissions ?? [], ...o?.origins ?? []].map(str); if (man.optional_permissions?.length || man.optional_host_permissions?.length) hear('#grant');
  api.permissions = freeze({ onAdded: event('permissions.onAdded'), onRemoved: event('permissions.onRemoved'), ...both({ contains: o => ask('perm-has', ...wants(o)), getAll: () => ask('perms'), request: o => ask('perm-ask', ...wants(o)), remove: o => ask('perm-del', ...wants(o)) }) });
  // ---------- la red ----------
  // Cada quien recibe solo las peticiones que cumplen su filtro; si quiere decidir, vale devolver el resultado o una promesa.
  kit.webRequest = () => {
    const live = new Map, web = { MAX_HANDLER_BEHAVIOR_CHANGED_CALLS_PER_10_MINUTES: 20, onAuthRequired: inert(), onActionIgnored: inert(), ...both({ handlerBehaviorChanged() {} }) }; let n = 0;
    for (const name of ['onBeforeRequest', 'onBeforeSendHeaders', 'onSendHeaders', 'onHeadersReceived', 'onBeforeRedirect', 'onResponseStarted', 'onCompleted', 'onErrorOccurred']) { const mine = new Map; web[name] = freeze({
      addListener(f, o, extra = []) { if (typeof f !== 'function') throw new TypeError('Invalid listener'); if (!isArr(o?.urls)) throw new TypeError("Missing required property 'urls'."); const block = extra.includes('blocking'); if (block && !has('webRequestBlocking')) throw new Error("You do not have permission to use blocking webRequest listeners. Be sure to declare the webRequestBlocking permission in your manifest."); if (mine.has(f)) return; mine.set(f, ++n); live.set(n, { f, extra }); ask('net', name, n, stringify(o), block).catch(N.report); },
      removeListener(f) { const id = mine.get(f); if (id) { mine.delete(f); live.delete(id); N.ask('net-del', [id]); } }, hasListener: f => mine.has(f), hasListeners: () => mine.size > 0,
    }); }
    api.webRequest = freeze(web);
    const text = b => { const f = {}; for (const p of b.split('&')) { const [k, v = ''] = p.split('=').map(s => { s = s.replace(/\+/g, ' '); try { return decodeURIComponent(s); } catch { return s; } }); (f[k] ??= []).push(v); } return f; };
    kit.net = async (id, name, d, l) => {
      const out = []; let sync = true; for (const [k, block] of l) { const w = live.get(k); if (!w) continue; const { body, ...c } = d; for (const h of ['requestHeaders', 'responseHeaders']) if (c[h]) c[h] = w.extra.includes(h) ? c[h].map(x => ({ ...x })) : U;
        if (body && w.extra.includes('requestBody')) { const s = atob(body); c.requestBody = /^[\w.~%+*=&-]+$/.test(s) && s.includes('=') ? { formData: text(s) } : { raw: [{ bytes: Uint8Array.from(s, x => x.charCodeAt(0)).buffer }] }; }
        try { const r = w.f(c); if (block && r) { sync &&= typeof r.then !== 'function'; out.push(r); } } catch (e) { N.report(e); } }
      if (!l.some(x => x[1])) return; const l2 = sync ? out : (await Promise.allSettled(out)).map(r => { if (r.reason) N.report(r.reason); return r.value; }); N.ask('verdict', [id, stringify(l2.filter(r => typeof r === 'object' && r))]);
    };
  };
  W.close = () => { N.ask('shut', []); };
  assign(W, { importScripts(...l) { for (const u of l) N.include(str(u)); }, skipWaiting: async () => {}, clients: { claim: async () => {}, matchAll: async () => [] } });
}
for (const k of keys(kit)) if (k !== 'net' && has(k)) kit[k]();
freeze(i18n); for (const k of ['chrome', 'browser']) Object.defineProperty(W, k, { value: api, writable: true, configurable: true });
})
