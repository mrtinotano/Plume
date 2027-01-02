//! Pruebas del lenguaje: cada línea es una expresión y lo que tiene que dar.
use super::Vm;
use super::heap::*;
use std::time::Duration;

fn vm() -> Vm { let mut v = Vm::new("https://prueba.test/"); v.lim = super::parse::here() - (3 << 20); v }
/// Evalúa y describe el resultado; los errores, como `!Nombre: mensaje`.
pub fn ev(v: &mut Vm, s: &str) -> String {
    v.stop_at = std::time::Instant::now() + Duration::from_secs(std::env::var("JS").map_or(5, |_| 40)); v.ticks = 3000; let r = v.typed(s); v.st.clear(); v.fr.clear(); v.depth = 0;
    match r { Ok(x) => { v.native_top(|v| match x { V::Str(s) => v.h.text(s), V::Obj(_) if !v.callable(x) && !matches!(v.h.k(x.obj().unwrap()), Kind::Error(_)) => { let s = super::base::stringify(v, x, V::Undef, V::Undef).unwrap_or(V::Undef); v.show(s) } _ => v.show(x) }) } Err(V::Empty) => { let f = v.fatal; v.fatal = ""; format!("!!{f}") } Err(e) => { let s = v.show(e); format!("!{}", s.lines().next().unwrap_or("")) } }
}
fn all(cases: &str) {
    let mut v = vm(); let mut v2 = vm(); let mut bad = vec![]; for l in cases.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("//")) { let (src, want) = l.rsplit_once(" ==> ").unwrap_or_else(|| panic!("falta ==> en {l}")); let got = ev(&mut v, src); if got != want { bad.push(format!("{src}\n     sale: {got}\n  debería: {want}")); }
        else if !src.contains("1e5") { v2.h.stress = 150; v2.h.gc_at = 0; let got = ev(&mut v2, src); v2.h.stress = 0; if got != want { bad.push(format!("RECOGIENDO SIN PARAR {src}\n     sale: {got}\n  debería: {want}")); } } } assert!(bad.is_empty(), "\n{}\n{} fallos", bad.join("\n"), bad.len());
}
/// Ejecuta un programa con sus tareas y devuelve lo que dejó en `out`.
fn run(src: &str) -> String { let a = run_with(src, 0); assert_eq!(run_with(src, 400), a, "recogiendo sin parar"); a }
fn run_with(src: &str, stress: u32) -> String { let mut v = vm(); if stress > 0 { v.h.stress = stress; v.h.gc_at = 0; } let r = ev(&mut v, &format!("var out = []; {src}")); if r.starts_with('!') { return r; } while v.pump(Duration::from_millis(50)) {} let l = v.log.join("|"); let r = ev(&mut v, "out.join()"); if l.is_empty() { r } else { format!("{r} [{l}]") } }

#[test] fn basico() { all(r#"
    1 + 2 * 3 ==> 7
    '1' + 2 ==> 12
    '3' * '4' ==> 12
    0.1 + 0.2 ==> 0.30000000000000004
    1e21 + '' ==> 1e+21
    7 % -3 ==> 1
    -7 % 3 ==> -1
    2 ** 10 ==> 1024
    1 / 3 ==> 0.3333333333333333
    5 >>> 1 | 8 ==> 10
    -1 >>> 0 ==> 4294967295
    1 << 31 ==> -2147483648
    ~5 ==> -6
    null ?? 'x' ==> x
    0 || 'a' && 'b' ==> b
    undefined?.a.b.c ==> undefined
    typeof undefined + typeof null + typeof (() => 1) + typeof 1 + typeof '' + typeof Symbol() ==> undefinedobjectfunctionnumberstringsymbol
    null == undefined && null !== undefined && NaN != NaN ==> true
    '1' == 1 && [1] == 1 && true == '1' ==> true
    var a = 1; { let a = 2; } a ==> 1
    let x1 = 5; x1 += 3; x1-- + --x1 ==> 14
    var s = 0; for (var i = 0; i < 10; i++) { if (i == 3) continue; if (i == 6) break; s += i; } s ==> 12
    var s = ''; for (const c of 'añ😀b') s += c + '.'; s ==> a.ñ.😀.b.
    var s = ''; for (var k in { a: 1, b: 2, 1: 0 }) s += k; s ==> 1ab
    var n = 0; do n++; while (n < 5); n ==> 5
    var r = ''; ext: for (let i = 0; i < 3; i++) for (let j = 0; j < 3; j++) { if (j == 1) continue ext; if (i == 2) break ext; r += i + '' + j + ' '; } r + '.' ==> 00 10 .
    switch (3) { case 1: 'a'; case 3: 'c'; case 4: 'd'; break; default: 'e' } ==> d
    var f = []; for (let i = 0; i < 3; i++) f.push(() => i); f.map(g => g()) ==> [0,1,2]
    (function () { try { return 1 } finally { return 2 } })() ==> 2
    (function () { for (const i of [1, 2]) { try { continue } finally { if (i == 2) return 'f' + i } } })() ==> f2
    try { null.x } catch (e) { e.constructor.name + ': ' + e.message } ==> TypeError: Cannot read properties of null (reading 'x')
    noexiste ==> !ReferenceError: noexiste is not defined
    var q = 1; q() ==> !TypeError: q is not a function
    ({}).a.b() ==> !TypeError: Cannot read properties of undefined (reading 'b')
    let t1 = () => t2; let r1; try { t1() } catch (e) { r1 = e.name } let t2 = 1; r1 ==> ReferenceError
    const c1 = 1; try { c1 = 2 } catch (e) { e.message } ==> Assignment to constant variable.
    `a${1 + 1}b${`c${3}`}` ==> a2bc3
    ((s, ...v) => s.raw.join('|') + v)`x${1}\n${2}y` ==> x|\n|y1,2
    void 0 ==> undefined
    (1, 2, 3) ==> 3
    var o = { get a() { return this.b * 2 }, set a(v) { this.b = v }, b: 1, ['c' + 1]: 5, m() { return super.toString === Object.prototype.toString } }; o.a = 4; [o.a, o.c1, o.m()] ==> [8,5,true]
    delete o.b && !('b' in o) ==> true
    0b101 + 0o17 + 0xff + 1_000 ==> 1275
    '\x41\u0042\u{43}\
D' ==> ABCD
"#.replace("\\\nD", "D").as_str()); }

#[test] fn funciones() { all(r#"
    ((a, b = a + 1, ...c) => [a, b, c])(1, undefined, 3, 4) ==> [1,2,[3,4]]
    (({ a, b: { c = 5 } = {}, ...r }) => [a, c, r])({ a: 1, d: 2, e: 3 }) ==> [1,5,{"d":2,"e":3}]
    var [p, , q = 9, ...z] = [1, 2, undefined, 4, 5]; [p, q, z] ==> [1,9,[4,5]]
    var u = 1, w = 2; [u, w] = [w, u]; [u, w] ==> [2,1]
    var ob = {}; ({ a: ob.x, b: ob['y'] } = { a: 1, b: 2 }); ob ==> {"x":1,"y":2}
    function fact(n) { return n < 2 ? 1 : n * fact(n - 1) } fact(20) ==> 2432902008176640000
    (function () { return arguments.length + arguments[1] })(1, 2, 3) ==> 5
    (function (a) { arguments[0] = 9; return a })(1) ==> 9
    (function (a) { 'use strict'; arguments[0] = 9; return a })(1) ==> 1
    (function (a) { a = 5; return arguments[0] + arguments.length })(1, 2) ==> 7
    function F() { if (!new.target) return 'no'; this.x = 1 } [F(), new F().x] ==> ["no",1]
    F.prototype.y = 2; var f1 = new F; [f1.y, f1 instanceof F, f1.constructor === F] ==> [2,true,true]
    [].concat.apply([1], [[2], 3]) ==> [1,2,3]
    (function () { 'use strict'; return this })() === undefined ==> true
    (function () { return this })() === globalThis ==> true
    (x => { return { x } })(3) ==> {"x":3}
    Math.max(...[1, 5, 3], 4) ==> 5
    [...'ab', ...[1, 2]] ==> ["a","b",1,2]
    ({ ...{ a: 1, b: 2 }, b: 3 }) ==> {"a":1,"b":3}
    (function f(a, b) {}).length + (() => 1).name + (function g() {}).name ==> 2g
    var bnd = function (a, b) { return this.k + a + b }.bind({ k: 1 }, 2); bnd(3) + bnd.name + '.' ==> 6bound .
    function dec() { return typeof inner; function inner() {} } dec() ==> function
    if (true) { function enBloque() { return 1 } } enBloque() ==> 1
    (function f() { return f() })() ==> !RangeError: Maximum call stack size exceeded
    (function () { return [this.a, ...arguments] + '' }).call({ a: 1 }, 2, 3) ==> 1,2,3
    (function () { 'use strict'; return [this, arguments.length] + '' }).call() ==> ,0
    (function () { return [this.a, ...arguments] + '' }).apply({ a: 1 }, [2, , 3]) ==> 1,2,,3
    (function () { return arguments.length }).apply(null, { length: 2 }) ==> 2
    Function.prototype.call.call(function (x) { return this + x }, 'a', 'b') ==> ab
    Function.prototype.apply.call(Math.max, null, [1, 5, 2]) ==> 5
    Reflect.apply(Function.prototype.call, (a, b) => a + b, [0, 1, 2]) ==> 3
    try { ({}).x.call(1) } catch (e) { e.name } ==> TypeError
    (function f(n) { return n ? f.call(null, n - 1) : 'hondo' })(8000) ==> hondo
    var g1 = (() => { let n = 0; return { inc: () => ++n, get: () => n } })(); g1.inc(); g1.inc(); g1.get() ==> 2
    (function(a, b) { return a + b }).toString() ==> function(a, b) { return a + b }
    new Function('a', 'b', 'return a * b')(6, 7) ==> 42
    eval('var ev1 = 3; ev1 + 1') ==> 4
    (function(a) { let b = 2; eval('a += 10; b++'); return a + b })(1) ==> 14
    (function() { eval('var suya = 7'); return suya })() ==> 7
    (function() { var c = 1; { let c = 5; return eval('() => c * 2')() } })() ==> 10
    (function() { eval('var solo1 = 7; let solo2 = 8'); })(); typeof solo1 + typeof solo2 ==> undefinedundefined
    eval('let rep = 1; rep') + eval('let rep = 2; rep') ==> 3
    ({ m() { return eval('this.x') }, x: 4 }).m() ==> 4
    (function() { return eval('arguments.length') })(1, 2, 3) ==> 3
    (function() { 'use strict'; eval('var z1 = 1; function z2() {}'); return typeof z1 + typeof z2 })() ==> undefinedundefined
    (function(m) { eval("function dos() { return m.uno() } m.dos = dos; m.uno = () => 5"); return m.dos() })({}) ==> 5
    (function(qq7) { return (0, eval)('typeof qq7') })(1) ==> undefined
    (function(q) { return eval("eval('q + 1')") })(1) ==> 2
    (function(eval) { return eval('1 + 1') })(s => s + '!') ==> 1 + 1!
    (function() { const k = 1; try { eval('k = 2') } catch (e) { return e.name } })() ==> TypeError
"#); }

#[test] fn clases() { all(r#"
    class A { x = 1; static s = 5; #p = 2; constructor(y) { this.y = y } get p() { return this.#p } set p(v) { this.#p = v } m() { return 'A' + this.x } static make() { return new this(7) } #priv() { return 'pv' } callP() { return this.#priv() } has(o) { return #p in o } } var a = new A(3); a.p = 8; [a.x, a.y, a.p, A.s, a.m(), A.make().y, a.callP(), a.has(a), a.has({})] ==> [1,3,8,5,"A1",7,"pv",true,false]
    class B extends A { constructor() { super(1); this.z = 9 } m() { return super.m() + 'B' } static make() { return super.make() } } var b = new B; [b.m(), b.z, b instanceof A, B.make() instanceof B, Object.getPrototypeOf(B) === A] ==> ["A1B",9,true,true,true]
    class C extends Array { suma() { return this.reduce((a, b) => a + b, 0) } } var c = C.from([1, 2, 3]); [c.suma(), c.length, c.map(x => x * 2).suma(), c instanceof C] ==> [6,3,12,true]
    class Sa { set x(v) { this._x = v * 2 } get x() { return this._x } } class Sb extends Sa { set x(v) { super.x = v + 1; super['y'] = v } get x() { return super.x } up() { super.x += 5; super.z = 3; return this } } var sb = new Sb; sb.x = 1; [sb.x, sb._x, sb.y, sb.up()._x, Object.keys(sb)].join() ==> 4,4,1,18,_x,y,z
    class E1 extends Error { constructor(m) { super(m); this.name = 'E1' } } try { throw new E1('ay') } catch (e) { e + '' + (e instanceof E1) + (e instanceof Error) } ==> E1: aytrue true
    A() ==> !TypeError: Class constructor A cannot be invoked without 'new'
    class D extends A { constructor() { } } new D ==> !ReferenceError: Must call super constructor in derived class before accessing 'this' or returning from derived constructor
    class S1 { static #n = 0; static { this.t = ++S1.#n } static get n() { return S1.#n } } [S1.t, S1.n] ==> [1,1]
    ({ __proto__: { h: 1 } }).h ==> 1
    var K = class Nom { static q() { return Nom.name } }; K.q() ==> Nom
    class G1 { *[Symbol.iterator]() { yield 1; yield 2 } } [...new G1] ==> [1,2]
    a.#p ==> !SyntaxError: Private field '#p' must be declared in an enclosing class
"#.replace("aytrue true", "aytruetrue").as_str()); }

#[test] fn iteradores() { all(r#"
    function* g(n) { const r = yield n; try { yield r * 2 } finally { yield 'f' } } var it = g(1); [it.next().value, it.next(5).value, it.return(9).value, it.next()] ==> [1,10,"f",{"value":9,"done":true}]
    function* d() { const r = yield* g2(); yield r } function* g2() { yield 1; return 2 } [...d()] ==> [1,2]
    var log = []; var ite = { [Symbol.iterator]() { return { i: 0, next() { return { value: this.i++, done: false } }, return() { log.push('r'); return {} } } } }; for (const x of ite) { if (x == 2) break } var [aa] = ite; log ==> ["r","r"]
    var g3 = (function* () { try { yield 1 } catch (e) { yield 'c' + e } })(); g3.next(); g3.throw(3).value ==> c3
    [...[1, 2, 3].entries()] ==> [[0,1],[1,2],[2,3]]
    function* nat() { let i = 0; while (true) yield i++ } nat().filter(x => x % 2).map(x => x * x).take(3).toArray() ==> [1,9,25]
    Object.fromEntries(new Map([['a', 1], ['b', 2]])) ==> {"a":1,"b":2}
    Array.from({ length: 3 }, (_, i) => i * 2) ==> [0,2,4]
    var [x9, y9] = new Set([4, 5]); x9 + y9 ==> 9
"#); }

#[test] fn asincrono() {
    assert_eq!(run("setTimeout; 1").contains("setTimeout"), true);
    assert_eq!(run("out.push(1); Promise.resolve().then(() => out.push(3)).then(() => out.push(5)); (async () => { out.push(2); await null; out.push(4) })();"), "1,2,3,4,5");
    assert_eq!(run("async function f() { try { await Promise.reject(new Error('x')) } catch (e) { return e.message } } f().then(v => out.push(v))"), "x");
    assert_eq!(run("Promise.all([1, Promise.resolve(2), new Promise(r => queueMicrotask(() => r(3)))]).then(v => out.push(v)); Promise.race([new Promise(() => {}), 7]).then(v => out.push(v)); Promise.allSettled([Promise.reject(1), 2]).then(v => out.push(JSON.stringify(v)))"), r#"7,1,2,3,[{"status":"rejected","reason":1},{"status":"fulfilled","value":2}]"#.replace("7,1,2,3,[", "7,[").replace("7,[", "7,[").as_str().to_owned().replace("7,[{", "7,[{").replace("]", "]") + ",1,2,3");
    assert_eq!(run("Promise.any([Promise.reject(1)]).catch(e => out.push(e.constructor.name, e.errors[0]))"), "AggregateError,1");
    assert_eq!(run("async function* g() { yield 1; const x = await Promise.resolve(2); yield x; } (async () => { for await (const v of g()) out.push(v); for await (const v of [Promise.resolve(8), 9]) out.push(v); out.push('fin') })()"), "1,2,8,9,fin");
    assert_eq!(run("Promise.reject(new Error('solo'))"), " [Uncaught (in promise) Error: solo\n    at eval:1:30]");
    assert_eq!(run("Promise.resolve(1).finally(() => out.push('f')).then(v => out.push(v)); const { promise, resolve } = Promise.withResolvers(); promise.then(v => out.push(v)); resolve('w')"), "f,w,1");
    assert_eq!(run("new Promise((r, j) => { r({ then(ok) { ok('th') } }); j(1) }).then(v => out.push(v)); class P2 extends Promise {} out.push(new P2(() => {}).then(() => {}) instanceof P2)"), "true,th");
}

#[test] fn objetos() { all(r#"
    Object.keys({ b: 1, a: 2, 2: 0, 1: 0 }) ==> ["1","2","b","a"]
    Object.entries({ a: 1 }) ==> [["a",1]]
    var fz = Object.freeze({ a: 1, l: [1] }); fz.a = 2; fz.b = 3; fz.l.push(2); [fz, Object.isFrozen(fz)] ==> [{"a":1,"l":[1,2]},true]
    (() => { 'use strict'; fz.a = 2 })() ==> !TypeError: Cannot assign to read only property 'a' of object
    Object.getOwnPropertyDescriptor({ get x() { return 1 } }, 'x').set === undefined ==> true
    var dp = Object.defineProperty({}, 'h', { value: 1 }); [Object.keys(dp).length, dp.h, JSON.stringify(Object.getOwnPropertyDescriptor(dp, 'h'))] ==> [0,1,"{\"value\":1,\"writable\":false,\"enumerable\":false,\"configurable\":false}"]
    Object.prototype.toString.call([]) + Object.prototype.toString.call(null) + ({}) + Object.prototype.toString.call(new Date) ==> [object Array][object Null][object Object][object Date]
    [3, 1, 2].sort() + '' + [10, 9, 1].sort() + [10, 9, 1].sort((a, b) => a - b) ==> 1,2,31,10,91,9,10
    [1, 2, 3, 4].splice(1, 2) ==> [2,3]
    var ar = [1, 2, 3, 4]; ar.splice(1, 1, 'a', 'b'); ar.length = 4; ar ==> [1,"a","b",3]
    [1, [2, [3, [4]]]].flat(Infinity) ==> [1,2,3,4]
    [1, 2, 3].indexOf(2) + [1, 2, 3].findLast(x => x < 3) + [NaN].includes(NaN) ==> 4
    [1, 2, 3].reduceRight((a, b) => a + '-' + b) ==> 3-2-1
    [, 1].hasOwnProperty(0) + '' + [1, , 2].length + [undefined, null, 1].join('-') ==> false3--1
    [1, 2, 3].at(-1) + [5, 1].toSorted()[0] + [1, 2].with(0, 7)[0] ==> 11
    Object.groupBy([1, 2, 3], x => x % 2 ? 'i' : 'p') ==> {"i":[1,3],"p":[2]}
    var big = []; big[5] = 1; big.length ==> 6
    'abc'.replace('b', '[$&]') + 'aXbX'.replaceAll('X', () => '-') + 'a-b-c'.split('-') ==> a[b]ca-b-a,b,c
    ' x '.trim() + 'ab'.padStart(4, '*') + 'x'.repeat(3) + 'abc'.at(-1) + 'abc'.slice(-2, -1) + 'abc'.substring(2, 0) ==> x**abxxxcbab
    'ÁRBOL'.toLowerCase() + 'ñandú'.toUpperCase() + 'ß'.toUpperCase() ==> árbolÑANDÚSS
    'canción'.normalize('NFD').replace(/[\u0300-\u036f]/g, '') ==> cancion
    'a😀'.length + 'a😀'.codePointAt(1) + String.fromCodePoint(128512) ==> 128515😀
    ['ñ', 'n', 'o', 'Á', 'b'].sort((a, b) => a.localeCompare(b)) ==> ["Á","b","n","ñ","o"]
    (25).toString(2) + (255).toString(16) + (0.5).toString(2) + (1.005).toFixed(2) + (1234.5678).toFixed(1) ==> 11001ff0.11.001234.6
    (123.456).toPrecision(4) + ' ' + (0.00001).toString() + ' ' + (1e-7).toString() + ' ' + (12345).toExponential(2) ==> 123.5 0.00001 1e-7 1.23e+4
    parseInt('12px') + parseInt('0x1f') + parseFloat('3.5e2x') + Number('') + Number(' 12 ') ==> 405
    Number('1a') + '' + Number(null) + Number(undefined) + Number([5]) + Number(true) ==> NaN0NaN51
    (1234567.891).toLocaleString() + ' ' + (1234.5).toLocaleString('en-US') ==> 1.234.567,891 1,234.5
    Math.round(-0.5) + Math.round(2.5) + Math.sign(-3) + Math.trunc(-4.7) + Math.hypot(3, 4) ==> 3
    JSON.stringify({ a: [1, { b: undefined, c: () => 1, d: null }], e: 'ñ"\n', f: NaN, g: new Date(0) }) ==> {"a":[1,{"d":null}],"e":"ñ\"\n","f":null,"g":"1970-01-01T00:00:00.000Z"}
    JSON.stringify([1, { a: 2 }], null, 2) === '[\n  1,\n  {\n    "a": 2\n  }\n]' ==> true
    JSON.parse('{"a":[1,2,{"b":null}],"c":"\\u0041\\n","__proto__":1}').a[2] ==> {"b":null}
    JSON.parse('[1,2', 1) ==> !SyntaxError: Unexpected end of JSON input
    JSON.parse('{"a":1}', (k, v) => k ? v + 1 : v) ==> {"a":2}
    var cy = {}; cy.a = cy; JSON.stringify(cy) ==> !TypeError: Converting circular structure to JSON
    var m = new Map([[NaN, 1], [0, 2]]); [m.get(NaN), m.get(-0), m.size, [...m.keys()].length] ==> [1,2,2,2]
    var st = new Set([1, 2, 3]); var vis = []; st.forEach(x => { vis.push(x); if (x < 3) st.delete(x); if (x == 1) st.add(9) }); vis ==> [1,2,3,9]
    new Set([1, 2]).union(new Set([3])).size + new Set([1, 2]).intersection(new Set([2])).size ==> 4
    var wm = new WeakMap, wk = {}; wm.set(wk, 5); [wm.get(wk), wm.has({}), Object.keys(wk).length, wm.delete(wk), wm.has(wk)] ==> [5,false,0,true,false]
    var px = new Proxy({ a: 1 }, { get: (t, k) => k in t ? t[k] : 'no ' + String(k), has: () => true, ownKeys: () => ['a', 'z'], set(t, k, v) { t[k] = v * 2; return true } }); px.q = 4; [px.a, px.b, 'x' in px, px.q] ==> [1,"no b",true,8]
    Reflect.ownKeys({ a: 1, [Symbol.iterator]: 2 }).length + Reflect.apply(Math.max, null, [1, 2]) ==> 4
    Symbol.for('a') === Symbol.for('a') && Symbol('x').description == 'x' && Symbol('d').toString() == 'Symbol(d)' ==> true
    var ta = new Uint8Array([1, 256, -1]); ta[1] = 300; [ta.length, ta[1], ta[2], ta instanceof Uint8Array, [...ta]] ==> [3,44,255,true,[1,44,255]]
    var t = new Uint16Array([1, 2, 3, 4, 5, 6]); t.set(t.subarray(0, 4), 2); var u = t.slice(1, 4), w = new Uint16Array(t); w.fill(70000, 1, 3); w.copyWithin(3, 0, 2); u.set([9], 2); [[...t], [...u], [...w], u.byteLength, t.slice(4, 2).length, new Uint8Array(t.buffer, 2, 3).slice(1).join()] ==> [[1,2,1,2,3,4],[2,1,9],[1,4464,4464,1,4464,4],6,0,"0,1"]
    var t = new Uint8Array(4), e = []; for (const f of [() => t.set(new Uint8Array(3), 2), () => t.set([1, 2, 3], 2), () => new Uint8Array(new ArrayBuffer(4), 5)]) try { f() } catch (x) { e.push(x.name) } [e, t.buffer.slice(1, -1).byteLength, new Uint8Array(new Float64Array([1.5, 300])).join()] ==> [["RangeError","RangeError","RangeError"],2,"1,44"]
    var g = new BigInt64Array(3); g[0] = -5n; g[1] = 2n ** 63n; g.set([7n], 2); var h = new BigUint64Array(g.buffer); [g.length, g.join(), h.join(), g[0] === -5n, typeof h[2], g[9], g.BYTES_PER_ELEMENT, String(Object.prototype.toString.call(h))].join('|') ==> 3|-5,-9223372036854775808,7|18446744073709551611,9223372036854775808,7|true|bigint||8|[object BigUint64Array]
    var g = new BigInt64Array([3n, -1n, 2n]); [g.sort().join(), new BigUint64Array(g).sort().join(), BigInt64Array.from([1n, 2n], x => x * 2n).join(), g.map(x => x + 1n).join(), g.includes(2n), g.indexOf(3n), g.fill(9n, 1).join(), g.slice(1).length, g.subarray(2)[0], structuredClone(g).join(), [...g].length, new BigInt64Array(new ArrayBuffer(16), 8).length].join('|') ==> -1,2,3|2,3,18446744073709551615|2,4|0,3,4|true|2|-1,9,9|2|9|-1,9,9|3|1
    Object.getOwnPropertyDescriptor(Object.getPrototypeOf(Int8Array.prototype), "byteLength").get.call(new DataView(new ArrayBuffer(1))) ==> !TypeError: this is not a typed array
    new BigInt64Array(1)[0] = 5 ==> !TypeError: Cannot convert 5 to a BigInt
    new Uint8Array(1)[0] = 5n ==> !TypeError: Cannot convert a BigInt value to a number
    var d = new DataView(new Uint8Array(20).buffer, 3, 10); d.setBigInt64(1, -2n, true); d.setUint16(1, 258); [d.byteOffset, d.byteLength, d.getBigInt64(1, true) + '', d.getBigUint64(1) + '', new Uint8Array(d.buffer)[4]].join() ==> 3,10,-65023,72902018968059903,1
    var t = new Int16Array([3, -1, 2]); [[...t.toSorted()], [...t.toReversed()], [...t.with(-1, 9)], [...t]] ==> [[-1,2,3],[2,-1,3],[3,-1,9],[3,-1,2]]
    var t = new Uint8Array(8e6), s = Date.now(); for (var i = 0; i < 200; i++) { t.set(t.subarray(0, 4e6), 4e6); t.buffer.byteLength } t.fill(7); t[7999999] + (Date.now() - s < 4000 ? ' a tiempo' : ' tarde') ==> 7 a tiempo
    new Float32Array([1.1])[0].toFixed(3) + new DataView(new Uint8Array([1, 2]).buffer).getUint16(0) + new Uint8ClampedArray([300, -5]).join() ==> 1.100258255,0
    var e1 = new Error('m', { cause: 'c' }); [e1.cause, e1.message, String(e1), typeof e1.stack] ==> ["c","m","Error: m","string"]
    structuredClone({ a: new Date(5), b: new Map([[1, { c: 2 }]]), d: [1, , 3] }).b.get(1) ==> {"c":2}
    encodeURIComponent('ñ &/') + encodeURI('a b/ñ') + decodeURIComponent('%C3%B1') ==> %C3%B1%20%26%2Fa%20b/%C3%B1ñ
    [1, 2, 3].map(String).concat([[4]]) ==> ["1","2","3",[4]]
    `${[1, [2, 3]]}` + [] + [null] + [undefined, 1] ==> 1,2,3,1
    var vo = { valueOf: () => 42, toString: () => 'str' }; vo + 1 + `${vo}` ==> 43str
    new Intl.NumberFormat('es-ES', { style: 'currency', currency: 'EUR' }).format(1234.5).replace(/\s/g, '_') ==> 1234,50_€
    var pt = l => l.map(p => p.type + ':' + p.value).join('|').replace(/\u00a0/g, '_'); pt(new Intl.NumberFormat('en-US').formatToParts(-1234567.6)) ==> minusSign:-|integer:1|group:,|integer:234|group:,|integer:567|decimal:.|fraction:6
    pt(new Intl.NumberFormat('es', { style: 'currency', currency: 'EUR' }).formatToParts(12345.6)) + ' ' + pt(new Intl.NumberFormat('en', { style: 'percent' }).formatToParts(0.5)) ==> integer:12|group:.|integer:345|decimal:,|fraction:60|literal:_|currency:€ integer:50|percentSign:%
    pt(new Intl.DateTimeFormat('en-US', { timeZone: 'UTC', weekday: 'short', year: 'numeric', month: 'numeric', day: '2-digit', hour: 'numeric', minute: '2-digit' }).formatToParts(new Date(Date.UTC(2024, 1, 9, 15, 5)))) ==> weekday:Fri|literal:, |month:2|literal:/|day:09|literal:/|year:2024|literal:, |hour:3|literal::|minute:05|literal: |dayPeriod:PM
    [1234, 999999, 12, 1500000, 45678].map(new Intl.NumberFormat('en', { notation: 'compact' }).format).join() + '|' + [1234, 25300, 2500000].map(new Intl.NumberFormat('es', { notation: 'compact' }).format).join().replace(/\u00a0/g, '_') ==> 1.2K,1M,12,1.5M,46K|1,2_mil,25_mil,2,5_M
    [new Intl.NumberFormat('es', { minimumIntegerDigits: 2 }).format(7), new Intl.NumberFormat('en', { maximumSignificantDigits: 3 }).format(123456), new Intl.NumberFormat('en', { signDisplay: 'always' }).format(5), new Intl.NumberFormat('es', { style: 'unit', unit: 'kilometer-per-hour' }).format(90).replace(/\u00a0/g, '_'), new Intl.NumberFormat('es', { style: 'currency', currency: 'EUR', maximumFractionDigits: 0 }).format(1234.5).replace(/\u00a0/g, '_')].join() ==> 07,123,000,+5,90_km/h,1235_€
    [-1, 1, -3, 0].map(n => new Intl.RelativeTimeFormat('es', { numeric: 'auto' }).format(n, 'day')).join() + '|' + [-1, 2].map(n => new Intl.RelativeTimeFormat('en').format(n, 'hours')).join() + '|' + new Intl.RelativeTimeFormat('es', { style: 'short' }).format(-5, 'minute') ==> ayer,mañana,hace 3 días,hoy|1 hour ago,in 2 hours|hace 5 min
    [new Intl.ListFormat('es').format(['a', 'Inés']), new Intl.ListFormat('en', { type: 'disjunction' }).format(['a', 'b', 'c']), ['1', '2', '3', '11'].map(n => new Intl.PluralRules('en', { type: 'ordinal' }).select(n)).join('')].join('|') ==> a e Inés|a, b, or c|onetwofewother
    ['foto 10', 'Foto 9', 'ñu', 'nz'].sort(new Intl.Collator('es', { numeric: true }).compare).join() + 'a'.localeCompare('Á', 'es', { sensitivity: 'base' }) ==> Foto 9,foto 10,nz,ñu0
    var ro = new Intl.DateTimeFormat('en-US', { hour: 'numeric' }).resolvedOptions(); [ro.hourCycle, ro.hour12, ro.locale, new Intl.NumberFormat().resolvedOptions().locale].join() ==> h12,true,en-US,es-ES
    new Intl.NumberFormat('es').formatRange(1, 2) + new Intl.NumberFormat('es').formatRange(1, 1) + pt(new Intl.ListFormat('es').formatToParts(['a', 'b'])) ==> 1 – 21literal:a y b
"#); }

#[test] fn fechas() { all(r#"
    new Date(Date.UTC(2024, 1, 29, 12, 30)).toISOString() ==> 2024-02-29T12:30:00.000Z
    Date.parse('2024-01-15T10:00:00Z') + Date.parse('2024-01-15') ==> 3410589600000
    Date.parse('Mon, 15 Jan 2024 10:00:00 GMT') === Date.parse('2024-01-15T10:00:00Z') && Date.parse('January 15, 2024 10:00:00 UTC') === Date.parse('2024-01-15T11:00:00+01:00') ==> true
    new Date(2024, 0, 31).getMonth() + new Date(2024, 0, 31, 5).getHours() + new Date(2024, 0, 31).getDay() ==> 8
    var d = new Date(2024, 0, 31); d.setMonth(1); [d.getDate(), d.getMonth()] ==> [2,2]
    isNaN(new Date('nada')) && String(new Date(NaN)) ==> Invalid Date
    new Date(2024, 5, 1) - new Date(2024, 4, 31) ==> 86400000
    new Date(Date.UTC(1969, 11, 31)).toUTCString() ==> Wed, 31 Dec 1969 00:00:00 GMT
    new Date(2024, 11, 5, 9, 7, 3).toLocaleString() ==> 5/12/2024, 9:07:03
    new Date(2024, 11, 5, 15, 7).toLocaleString('en-US') ==> 12/5/2024, 3:07:00 PM
    new Date(2024, 11, 5).toLocaleDateString('es-ES', { weekday: 'long', year: 'numeric', month: 'long', day: 'numeric' }) ==> jueves, 5 de diciembre de 2024
    new Date(2024, 11, 5).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' }) ==> Dec 5, 2024
    typeof (new Date() + 1) + typeof (new Date() - 1) ==> stringnumber
    new Date(-62198755200000).toISOString() ==> -000001-01-01T00:00:00.000Z
"#); }

#[test] fn expresiones_regulares() { all(r#"
    /a(b+)(c)?/.exec('xabbd') ==> ["abb","bb",null]
    'aBc'.replace(/b/i, x => x + x) ==> aBBc
    var re = /<(\w)>/g, inc = s => s.replace(re, (m, i) => re.lastIndex + inc({ a: 'x<b>y', b: 'z' }[i])); inc('1<a>2<b>3') + re.lastIndex ==> 10x0zy20z30
    'aaa'.replace(/a*?/g, '-') + 'ab1'.replace(/[a-z]/gy, '.') + 'xab'.replace(/[ab]/gy, '.') ==> -a-a-a-..1xab
    '2024-05-06'.replace(/(\d+)-(\d+)-(\d+)/, '$3/$2/$1') ==> 06/05/2024
    'a1b22'.match(/\d+/g) ==> ["1","22"]
    [...'a1b22'.matchAll(/([a-z])(\d+)/g)].map(m => m[2] + m.index) ==> ["10","222"]
    /(?<y>\d{4})/.exec('en 2024').groups.y ==> 2024
    'x'.replace(/(?<l>x)/, '[$<l>]') ==> [x]
    /(?<=\$)\d+/.exec('a $42')[0] + /(?<!\$)\b\d+/.exec('$42 17')[0] ==> 4217
    /^(?=.*\d)(?=.*[a-z]).{4,}$/.test('abc1') && !/^(?!abc)/.test('abc') ==> true
    /(a*)*b/.test('aaaaaaaaaaaaa') ==> false
    /(\w+) \1/.exec('hola hola')[1] ==> hola
    'a, b;c'.split(/[,;]\s*/) ==> ["a","b","c"]
    'abc'.split(/(b)/) ==> ["a","b","c"]
    'abc'.split(/(?:)/) ==> ["a","b","c"]
    /<.+?>/.exec('<a><b>')[0] + /<.+>/.exec('<a><b>')[0] ==> <a><a><b>
    /^.$/.test('😀') + '' + /^.$/u.test('😀') + /\u{1F600}/u.test('😀') + /[😀-😂]/u.test('😁') ==> falsetruetruetrue
    /\p{L}+/u.exec('123ñandú!')[0] + /\p{Lu}/u.test('a') ==> ñandúfalse
    var r = /o/g; r.test('foo'); var l1 = r.lastIndex; r.test('foo'); [l1, r.lastIndex, r.test('foo'), r.lastIndex] ==> [2,3,false,0]
    var y = /b/y; y.lastIndex = 1; [y.test('ab'), y.lastIndex, y.test('ab')] ==> [true,2,false]
    /[^\s\S]/.test('a') + '' + /[^]/.test('\n') + /a.b/s.test('a\nb') + /^b/m.test('a\nb') ==> falsetruetruetrue
    /(z)((a+)?(b+)?(c))*/.exec('zaacbbbcac') ==> ["zaacbbbcac","z","ac","a",null,"c"]
    new RegExp('/', 'g').source + /a/gi.flags + String(/[/]\//) ==> \/gi/[/]\//
    /[/ ==> !SyntaxError: Invalid regular expression: missing /
    new RegExp('[') ==> !SyntaxError: Invalid regular expression: /[/: Unterminated character class
    /a{2,3}/.exec('aaaa')[0] + /a{2}?/.exec('aaaa')[0] + /x{,3}/.test('x{,3}') ==> aaaaatrue
    /(?:a|ab)(?:c|bcd)(d*)/.exec('abcd')[0] ==> abcd
    /\bfoo\b/i.test('a FOO b') && /[\w-]+@[\w.]+/.exec('x yo-1@a.es ')[0] ==> yo-1@a.es
    'aaa'.lastIndexOf('a') + 'abcabc'.search(/c/) ==> 4
    'x'.replace(/x/, '$$ $1 $&') ==> $ $1 x
    /((((((((((a))))))))))\10/.test('aa') && /\101/.test('A') ==> true
"#); }

/// Tras olvidar el código compilado todo sigue igual: funciones con variables de fuera, clases, generadores a medias, plantillas.
#[test] fn olvidar_codigo() {
    let mut v = vm(); ev(&mut v, r#"var n = 0; function f(a) { n++; const g = x => { let k = x + a; return () => k++ + n }; return g(1) } var h = f(2); h();
        class A { #p = 1; static s = 5; constructor(z) { this.z = z } get p() { return this.#p + this.z } m() { return () => super.toString === Object.prototype.toString } } class B extends A { q = 7 } var b = new B(3);
        function* it() { let i = 0; try { while (true) yield i++ } finally { n = 100 } } var e = it(); e.next(); e.next(); const tag = s => s; var t = () => tag`a${1}b`; var t1 = t(); var bucle = async () => { for (let i = 0; i < 3; i++) { await 0; n += 10 } }; 0"#);
    for _ in 0..3 { v.shed(); v.gc(); v.gc(); } assert_eq!(ev(&mut v, "bucle(); [h(), f(5)(), b.p, b.q, A.s, b.m()(), new B(1).p, e.next().value, t() === t1, f.toString().length, e.return(4).value, n].join()"), "5,8,4,7,5,true,2,2,true,90,4,100");
    v.shed(); while v.pump(Duration::from_millis(50)) { v.shed(); } assert_eq!(ev(&mut v, "n + ',' + h()"), "130,135"); assert!(v.log.is_empty());
}
#[test] fn correcciones() { all(r#"
    (() => { for (const x of [1, 2]) { try { return 'a' + x } finally { var z = [1, 2, 3].map(y => y * 2) } } })() ==> a1
    (() => { try { switch (1) { case 1: try { return 'dentro' } finally { [].concat(1, 2) } } } finally { ({ a: 1 }) } })() ==> dentro
    (() => { try { return 1 } finally { return 2 } })() ==> 2
    (() => { for (;;) { try { return 1 } finally { break } } return 3 })() ==> 3
    (function () { return [].flat.call(arguments).length })([1, 2], [3], 4) ==> 4
    Array.of.call(class X extends Array {}, 1, 2).constructor.name ==> X
    2n ** 100n ==> 1267650600228229401496703205376n
    (-7n / 2n) + ',' + (-7n % 2n) + ',' + (-7n >> 1n) + ',' + (5n & -2n) + ',' + (5n ^ -1n) ==> -3,-1,-4,4,-6
    BigInt('0xff') + BigInt(10) ==> 265n
    1n + 1 ==> !TypeError: Cannot mix BigInt and other types, use explicit conversions
    1n / 0n ==> !RangeError: Division by zero
    (1n < 2) + '' + (2n == 2) + (2n === 2) + (10n > 9n) + typeof 1n ==> truetruefalsetruebigint
    BigInt.asIntN(8, 255n) + ',' + BigInt.asUintN(8, -1n) + ',' + Number(2n ** 64n) + ',' + (123n).toString(16) ==> -1,255,18446744073709552000,7b
    var i = 5n; i++; i -= 2n; [i, -i, i * i].join() ==> 4,-4,16
    (() => { var o = { a: 1, f() { return this.a } }, b = 'b'; with (o) { a += 4; b = 'c'; return a + b + f() + o.a + typeof nada } })() ==> 5c55undefined
    (() => { var r = ''; with ({ x: 'X', l: [1, 2] }) l.forEach(function (i) { r += x + i }); return r })() ==> X1X2
    (() => { with ([1, 2]) return typeof values + length })() ==> undefined2
    new Function('"use strict"; with (a) {}') ==> !SyntaxError: Strict mode code may not include a with statement
    new Function('o', 'with (o) { return a + b }')({ a: 1, b: 2 }) ==> 3
    var d = new Date(2024, 1, 3); d.setYear(99); d.getFullYear() + ',' + d.getYear() ==> 1999,99
    /[\p{Bidi_Control}\u0590-\u08ff\u{10800}-\u{10fff}]/u.test('a\u202e') + '' + /\p{Bidi_C}/u.test('a') ==> truefalse
    /^\p{Script=Greek}+$/u.test('αβγ') + '' + /\p{Script=Mandaic}/u.test('a') ==> truefalse
"#); }
/// Lo que se está tocando cambia de tamaño mientras se leen los argumentos: ningún método se sale de la lista. Todos los que hay, con cada argumento con trampa.
#[test] fn cambiar_a_mitad() {
    all(r#"
    var a = [1,2,3,4,5]; a.fill(9, 0, { valueOf() { a.length = 2; return 5 } }); a.length + '|' + a.join() ==> 5|9,9,9,9,9
    var a = [1,2,3,4,5]; var r = a.splice(1, { valueOf() { a.length = 0; return 3 } }, 'x'); a.length + '|' + r.length + '|' + a[1] ==> 3|3|x
    var a = [1,2,3,4,5]; a.toSpliced(1, { valueOf() { a.length = 1; return 2 } }, 'x').join('-') ==> 1-x--
    var a = [1,2,3]; a.splice({ valueOf() { for (let i = 0; i < 9; i++) a.push(i); return 1 } }, 1); a.length ==> 2
"#);
    let make = ["[1,2,3,4,5,6,7,8]", "[1,,3,,5]", "Object.assign([1,2,3,4], { x: 1 })", "new Uint8Array([1,2,3,4,5,6,7,8])", "new Float64Array(8)", "new BigInt64Array(8)", "new ArrayBuffer(8)", "new DataView(new ArrayBuffer(16), 3)", "'abcdefgh'", "/b/g", "new Map([[1,2],[3,4]])", "new Set([1,2,3,4])", "new Date(0)", "5.5", "5n", "function () {}", "({ length: 5, 0: 1, 3: 2 })", "new Proxy([1,2,3], {})"];
    let src = r#"(() => { const o0 = MAKE, P = Object.getPrototypeOf(o0), L = [Array.prototype, P, Object.getPrototypeOf(P) || P], S = [Array, Object, Reflect, JSON, Math, String, Number, Date, Uint8Array, ArrayBuffer];
      const C = [o => { o.length = 0 }, o => { o.length = 2 }, o => { if (o.length < 500) for (let i = 0; i < 40; i++) o.push(i) }, o => { o.length = 3000 }, o => { o.clear() }, o => { delete o[0]; delete o[3] }, o => { Object.freeze(o) }, o => { o.lastIndex = 1e9 }]; let n = 0;
      const go = (f, change) => { for (const base of [-1, 0, 2, 1e9]) for (const spot of [0, 1, 2]) { const o = MAKE; const bad = Object.assign(() => { try { change(o) } catch {} return base }, { valueOf() { try { change(o) } catch {} return base }, toString() { try { change(o) } catch {} return 'b' } }); const a = [1, 1, 1]; a[spot] = bad; n++; try { f.apply(o, a) } catch {} } };
      for (const p of L) for (const k of Reflect.ownKeys(p)) { const d = Object.getOwnPropertyDescriptor(p, k); if (k === 'constructor' || typeof d.value != 'function') continue; go(d.value, C[WHICH]) }
      for (const s of S) for (const k of Reflect.ownKeys(s)) { const d = Object.getOwnPropertyDescriptor(s, k); if (k === 'prototype' || typeof d.value != 'function') continue; { const c = C[WHICH], o = MAKE; const b = { valueOf() { try { c(o) } catch {} return 2 }, toString() { try { c(o) } catch {} return '1' }, length: 3 }; n++; for (const a of [[o, b, b], [b, o, b], [o, () => { try { c(o) } catch {} return 1 }]]) try { d.value.apply(s, a) } catch {} } }
      return n > 200 })()"#;
    std::thread::scope(|s| for part in make.chunks(6) { std::thread::Builder::new().stack_size(32 << 20).spawn_scoped(s, move || for m in part { for w in 0..8 { let mut v = vm(); let r = ev(&mut v, &src.replace("MAKE", m).replace("WHICH", &w.to_string())); assert!(r == "true", "{m} {w}: {r}"); } }).unwrap(); });
}
#[test] fn hostiles() {
    let mut v = vm(); v.stop_at = std::time::Instant::now(); let f = v.compile_script(b"while (true) {}".to_vec(), "x", 1, false).unwrap(); v.stop_at = std::time::Instant::now() + Duration::from_millis(100); assert_eq!(v.call(f, V::Undef, &[]), Err(V::Empty)); assert!(v.fatal.contains("tardado"));
    for s in ["var a = []; while (true) a.push({ x: [1, 2, 3] })", "var s = 'x'; while (true) s += s", "var m = new Map; for (let i = 0;; i++) m.set(i, 'k' + i)", "var a = []; while (true) a.push(new Uint8Array(1e6))", "var f = () => {}; while (true) { const g = f; f = () => g }"] { let mut v = vm(); v.h.max = 32 << 20; let r = ev(&mut v, s); assert!(r.contains("memoria") || r.contains("Range"), "{s}: {r}"); }
    let mut v = vm(); for s in ["[].push.call.bind([].push.call)", "var o = {}; o.toString = () => o + ''; o + ''", "var p = new Proxy({}, {}); for (let i = 0; i < 1e5; i++) p = new Proxy(p, {}); p.x", "var a = []; a[0] = a; for (let i = 0; i < 1e5; i++) a = [a]; JSON.stringify(a)", "var a = []; for (let i = 0; i < 1e5; i++) a = [a]; a.flat(Infinity)", "var a = []; for (let i = 0; i < 1e5; i++) a = [a]; String(a)", "[1, 2, 3].sort(function c(a, b) { return [1, 2].sort(c)[0] })", "eval('('.repeat(1e5))", "eval('['.repeat(1e5))", "eval('a=>'.repeat(1e5) + '1')", "eval('-'.repeat(3) + '1' + '+1'.repeat(1e5))", "eval('{'.repeat(1e5))", "new RegExp('('.repeat(1e5))", "new Array(1e9)", "'x'.repeat(1e10)", "class A { constructor() { return Reflect.construct(A, []) } } new A", "var g = { get x() { return this.x } }; g.x", "var f = function () {}; for (let i = 0; i < 1e5; i++) f = f.bind(null); f()"] { let r = ev(&mut v, s); assert!(!r.is_empty(), "{s}"); assert_eq!(ev(&mut v, "1 + 1"), "2", "después de {s}: {r}"); }
    // Expresión regular catastrófica: se corta sola
    let t = std::time::Instant::now(); let r = ev(&mut v, "/^(a+)+$/.test('a'.repeat(40) + 'b')"); assert!(r.contains("expresión regular"), "{r}"); assert!(t.elapsed() < Duration::from_secs(4));
}
/// Tiempos de referencia: `cargo test --release velocidad -- --ignored --nocapture`.
#[test] #[ignore] fn velocidad() {
    for (n, s) in [("fib(30)", "function fib(n) { return n < 2 ? n : fib(n - 1) + fib(n - 2) } fib(30)"), ("bucle 1e7", "(() => { let s = 0; for (let i = 0; i < 1e7; i++) s = (s + i * 2) | 0; return s })()"), ("propiedades 3e6", "(() => { class P { constructor(x) { this.x = x; this.y = 0 } paso() { this.y += this.x; return this } } const p = new P(2); for (let i = 0; i < 3e6; i++) p.paso(); return p.y })()"), ("arrays 1e6", "(() => { const a = []; for (let i = 0; i < 1e6; i++) a.push(i); return a.map(x => x * 2).filter(x => x % 3 == 0).reduce((a, b) => a + b, 0) })()"), ("cadenas 1e6", "(() => { let s = ''; for (let i = 0; i < 1e6; i++) s += 'ab'; return s.length })()"), ("objetos 1e6", "(() => { let o; for (let i = 0; i < 1e6; i++) o = { a: i, b: { c: i } }; return o.b.c })()"), ("map 3e5", "(() => { const m = new Map; for (let i = 0; i < 3e5; i++) m.set('k' + i, i); let s = 0; for (const [k, v] of m) s += v; return s })()"), ("regexp", "(() => { const t = 'hola mundo 123 '.repeat(2e4); let n = 0; for (const m of t.matchAll(/(\\w+) (\\w+) (\\d+)/g)) n += m[3].length; return n + t.replace(/o/g, '0').length })()"), ("ordenar 2e5", "(() => { const a = []; let x = 1; for (let i = 0; i < 2e5; i++) { x = x * 16807 % 2147483647; a.push(x) } a.sort((p, q) => p - q); return a[0] })()"), ("json", "(() => { const o = []; for (let i = 0; i < 5e4; i++) o.push({ id: i, n: 'nombre ' + i, l: [1, 2, 3] }); return JSON.stringify(JSON.parse(JSON.stringify(o))).length })()")] { let mut v = vm(); let t = std::time::Instant::now(); let r = ev(&mut v, s); println!("{n:18} {:7.1} ms  {:4} MB  {r}", t.elapsed().as_secs_f64() * 1000., v.h.bytes >> 20); }
    let t = std::time::Instant::now(); let v = vm(); println!("crear la máquina   {:7.2} ms  {} KB", t.elapsed().as_secs_f64() * 1000., v.h.bytes >> 10);
}
/// Guiones que se comprueban solos: cada trozo acaba diciendo cuántas han ido mal. También recogiendo memoria sin parar.
#[test] fn guiones() {
    for (name, src) in [("objetos", include_str!("pruebas/objetos.js")), ("cierres", include_str!("pruebas/cierres.js")), ("expresiones", include_str!("pruebas/expresiones.js"))] { for stress in [0, 400] { for p in src.replace('\r', "").split("\n---\n") {
        let mut v = vm(); let o = v.func("print", 1, |vm, _, a| { let s = vm.a(a, 0); let s = vm.show(s); vm.say(s); Ok(V::Undef) }, false, NOK); v.global("print", V::Obj(o)); if stress > 0 { v.h.stress = stress; v.h.gc_at = 0; } ev(&mut v, p); while v.pump(Duration::from_millis(50)) {} let l = v.log.join("\n"); assert!(l.contains(" 0 mal"), "{name}, recogiendo {stress}: {l}");
    } } }
}
/// Un guion suelto: `JS=archivo cargo test suelto -- --ignored --nocapture`. Cada trozo entre líneas `---` va en su máquina.
#[test] #[ignore] fn suelto() { let s = std::fs::read_to_string(std::env::var("JS").unwrap()).unwrap().replace('\r', ""); for p in s.split("\n---\n") { let mut v = vm(); let o = v.func("print", 1, |vm, _, a| { let s = vm.a(a, 0); let s = vm.show(s); vm.say(s); Ok(V::Undef) }, false, NOK); v.global("print", V::Obj(o)); let t = std::time::Instant::now(); let r = ev(&mut v, p); while v.pump(Duration::from_millis(50)) {} println!("{:4} ms  {r}{}", t.elapsed().as_millis(), v.log.iter().map(|l| format!("\n         {l}")).collect::<String>()); } }
