// Piezas del lenguaje que se escriben mejor en JavaScript. Se leen la primera vez que algo las usa.
// `N` son funciones del motor: nada de aquí puede depender de lo que una página haya cambiado en los objetos de todos.
(N => {
'use strict';
const { call, define, isCtor } = N, { iterator, asyncIterator } = Symbol;
const method = (o, k) => { const f = o[k]; if (f === undefined || f === null) return; if (typeof f !== 'function') throw new TypeError(`${typeof f} is not a function`); return f; };
return {
  async fromAsync(items, mapper, self, C) {
    if (mapper !== undefined && typeof mapper !== 'function') throw new TypeError('Array.fromAsync: the mapper is not a function');
    const wait = method(items, asyncIterator), now = wait ? undefined : method(items, iterator); let k = 0;
    if (wait || now) { const r = isCtor(C) ? new C : []; for await (let v of { __proto__: null, [wait ? asyncIterator : iterator]: () => call(wait ?? now, items) }) { if (mapper) v = await call(mapper, self, v, k); define(r, k++, v); } r.length = k; return r; }
    const l = N.object(items), n = N.len(l), r = isCtor(C) ? new C(n) : N.list(n); for (; k < n; k++) { let v = await l[k]; if (mapper) v = await call(mapper, self, v, k); define(r, k, v); } r.length = n; return r;
  },
};
})
