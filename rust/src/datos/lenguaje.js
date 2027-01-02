// Piezas del lenguaje que se escriben mejor en JavaScript. Se leen la primera vez que algo las usa.
// `N` son funciones del motor: nada de aquí puede depender de lo que una página haya cambiado en los objetos de todos.
(N => {
'use strict';
const { call, define, isCtor } = N, { iterator, asyncIterator } = Symbol;
const method = (o, k) => { const f = o[k]; if (f === undefined || f === null) return; if (typeof f !== 'function') throw new TypeError(`${typeof f} is not a function`); return f; };
const isObj = v => typeof v === 'function' || (typeof v === 'object' && v !== null);
// Cierra los que queden abiertos, del último al primero. `e`: lo que ha fallado ya, que es lo que cuenta.
const closeAll = (l, e, last) => { for (let i = l.length; i--;) if (l[i]) try { N.close(l[i], !!e); } catch (x) { e ??= { x }; } if (last) try { N.close(last, !!e); } catch (x) { e ??= { x }; } if (e) throw e.x; };
const or = (f, l, last) => { try { return f(); } catch (x) { closeAll(l, { x }, last); } };
const zipMode = o => { if (o !== undefined && !isObj(o)) throw new TypeError('The options are not an object'); let mode = o === undefined ? o : o.mode, pad; if (mode === undefined) mode = 'shortest'; if (mode !== 'shortest' && mode !== 'longest' && mode !== 'strict') throw new TypeError("The mode must be 'shortest', 'longest' or 'strict'"); if (mode === 'longest' && o !== undefined) { pad = o.padding; if (pad !== undefined && !isObj(pad)) throw new TypeError('The padding is not an object'); } return { mode, pad }; };
const uneven = () => ({ x: new TypeError('The iterators do not have the same length') });
const zipped = (its, n, mode, fill, end) => {
  const open = []; for (let i = 0; i < n; i++) define(open, i, its[i]);
  return N.helper(() => {
    if (!n) return; const r = [];
    for (let i = 0; i < n; i++) {
      let v; if (!its[i]) v = fill[i]; else {
        let s; try { s = N.step(its[i]); } catch (x) { open[i] = undefined; closeAll(open, { x }); }
        if (s) v = s[0]; else {
          open[i] = undefined; if (mode === 'shortest') { closeAll(open); return; }
          if (mode === 'strict') { if (i) closeAll(open, uneven()); for (let k = 1; k < n; k++) { let more; try { more = N.skip(its[k]); } catch (x) { open[k] = undefined; closeAll(open, { x }); } if (more) closeAll(open, uneven()); open[k] = undefined; } return; }
          let any = false; for (let k = 0; k < n; k++) if (open[k]) any = true; if (!any) return; its[i] = undefined; v = fill[i];
        }
      } define(r, i, v);
    } return [end(r)];
  }, () => closeAll(open));
};
return {
  concat(...l) {
    const f = []; for (let i = 0; i < l.length; i++) { if (!isObj(l[i])) throw new TypeError('Iterator.concat: not an object'); const m = method(l[i], iterator); if (!m) throw new TypeError('Iterator.concat: not iterable'); define(f, i, m); }
    let i = 0, it; return N.helper(() => { for (;;) { if (!it) { if (i >= l.length) return; it = N.direct(call(f[i], l[i])); i++; } const r = N.step(it); if (r) return r; it = undefined; } }, () => { if (it) N.close(it); });
  },
  zip(input, o) {
    if (!isObj(input)) throw new TypeError('Iterator.zip: not an object'); const { mode, pad } = zipMode(o), its = [], fill = []; let n = 0; const all = N.iter(input);
    for (;;) { const r = or(() => N.step(all), its); if (!r) break; define(its, n, or(() => N.flat(r[0]), its, all)); n++; }
    if (mode === 'longest') { let p = pad !== undefined && or(() => N.iter(pad), its); for (let i = 0; i < n; i++) { const r = p && or(() => N.step(p), its); if (!r) p = undefined; define(fill, i, r ? r[0] : undefined); } if (p) or(() => N.close(p), its); }
    return zipped(its, n, mode, fill, l => l);
  },
  zipKeyed(input, o) {
    if (!isObj(input)) throw new TypeError('Iterator.zipKeyed: not an object'); const { mode, pad } = zipMode(o), its = [], fill = [], keys = []; let n = 0; const all = N.keys(input);
    for (let i = 0; i < all.length; i++) { const k = all[i]; if (!or(() => N.shown(input, k), its)) continue; const v = or(() => input[k], its); if (v === undefined) continue; define(keys, n, k); define(its, n, or(() => N.flat(v), its)); n++; }
    if (mode === 'longest') for (let i = 0; i < n; i++) define(fill, i, pad === undefined ? undefined : or(() => pad[keys[i]], its));
    return zipped(its, n, mode, fill, l => { const r = { __proto__: null }; for (let i = 0; i < n; i++) define(r, keys[i], l[i]); return r; });
  },
  chunks(it, n) { let end = false; return N.helper(() => { if (end) return; const l = []; for (let k = 0; k < n; k++) { const r = N.step(it); if (!r) { end = true; return k ? [l] : undefined; } define(l, k, r[0]); } return [l]; }, () => N.close(it)); },
  windows(it, n, under) {
    let l = [], k = 0, end = false; return N.helper(() => { if (end) return; for (;;) { const r = N.step(it); if (!r) { end = true; return under === 'allow-partial' && k && k < n ? [l] : undefined; } if (k === n) { const m = []; for (let i = 1; i < n; i++) define(m, i - 1, l[i]); l = m; k--; } define(l, k++, r[0]); if (k === n) { const m = []; for (let i = 0; i < n; i++) define(m, i, l[i]); return [m]; } } }, () => N.close(it));
  },
  async disposeAsync(o) { const l = N.pile(o); if (l) for (let r; (r = N.disp(l));) try { await r[0]; } catch (x) { N.fail(l, x); } },
  async fromAsync(items, mapper, self, C) {
    if (mapper !== undefined && typeof mapper !== 'function') throw new TypeError('Array.fromAsync: the mapper is not a function');
    const wait = method(items, asyncIterator), now = wait ? undefined : method(items, iterator); let k = 0;
    if (wait || now) { const r = isCtor(C) ? new C : []; for await (let v of { __proto__: null, [wait ? asyncIterator : iterator]: () => call(wait ?? now, items) }) { if (mapper) v = await call(mapper, self, v, k); define(r, k++, v); } r.length = k; return r; }
    const l = N.object(items), n = N.len(l), r = isCtor(C) ? new C(n) : N.list(n); for (; k < n; k++) { let v = await l[k]; if (mapper) v = await call(mapper, self, v, k); define(r, k, v); } r.length = n; return r;
  },
};
})
