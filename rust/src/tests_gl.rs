//! Pruebas del lector de programas de WebGL y del dibujante.
use crate::{glsl, lanes::*};
use std::time::Instant;
/// Ejecuta `src` y da lo que sale en gl_FragColor (o en la primera salida) en los puntos 0..4.
pub fn ev(src: &str, frag: bool, uni: &[u32]) -> Result<Vec<[f32; 4]>, String> {
    let s = glsl::compile(src, frag)?; let mut r = vec![]; let e = Env { uni, units: &[], until: Instant::now() + std::time::Duration::from_secs(2) }; setup(&s.code, &mut r, &e);
    if let Some(c) = s.sys.get("coord") { for i in 0..W { if c[0] != u32::MAX { r[c[0] as usize][i] = ((i % 4 % 2) as f32 + (i / 4 * 2) as f32 + 0.5).to_bits(); } if c[1] != u32::MAX { r[c[1] as usize][i] = ((i % 4 / 2) as f32 + 0.5).to_bits(); } } }
    if let Some(a) = s.sys.get("alive") { r[a[0] as usize] = [!0; W]; }
    if !run(&s.code, &s.code.ops, &mut r, &e) { return Err("tiempo".into()); }
    let o = s.sys.get("color").or(s.sys.get("pos")).cloned().unwrap_or_else(|| s.outs[0].regs.clone()); let alive = s.sys.get("alive").map(|a| r[a[0] as usize]);
    Ok((0..8).map(|i| if alive.is_some_and(|a| a[i] == 0) { [-99.; 4] } else { std::array::from_fn(|k| o.get(k).map_or(0., |&x| f32::from_bits(r[x as usize][i]))) }).collect())
}
fn t(name: &str, src: &str, want: [f32; 4]) { t2(name, src, &[want]) }
fn t2(name: &str, src: &str, want: &[[f32; 4]]) {
    let full = if src.contains("void main") { src.to_string() } else { format!("precision highp float; void main(){{ {src} }}") }; match ev(&full, true, &[1f32.to_bits(), 2f32.to_bits(), 3f32.to_bits(), 4f32.to_bits(), 5f32.to_bits(), 6f32.to_bits(), 7f32.to_bits(), 8f32.to_bits(), 9f32.to_bits()]) {
        Err(e) => panic!("{name}: {e}"), Ok(o) => for (i, w) in want.iter().enumerate() { if !o[i].iter().zip(w).all(|(a, b)| (a - b).abs() < 1e-4 * b.abs().max(1.) || a == b) { panic!("{name} [{i}]: {:?} y no {:?}", o[i], w); } } }
}
#[test] fn programas() {
    t("suma", "gl_FragColor = vec4(1.0, 2.0*3.0, 7.0/2.0, -1.0);", [1., 6., 3.5, -1.]);
    t("swizzle", "vec4 v = vec4(1.,2.,3.,4.); v.xy = v.yx; v.zw *= 2.; gl_FragColor = v.wzyx;", [8., 6., 1., 2.]);
    t("mat", "mat2 m = mat2(1.,2.,3.,4.); vec2 v = m * vec2(1.,1.); vec2 w = vec2(1.,1.) * m; gl_FragColor = vec4(v, w);", [4., 6., 3., 7.]);
    t("mat4", "mat4 m = mat4(2.); m[3] = vec4(1.,2.,3.,1.); gl_FragColor = m * vec4(1.,1.,1.,1.);", [3., 4., 5., 1.]);
    t("matmat", "mat3 a = mat3(1.,2.,3.,4.,5.,6.,7.,8.,10.); mat3 b = inverse(a) * a; gl_FragColor = vec4(b[0][0], b[1][1], b[2][2], b[0][1]);", [1., 1., 1., 0.]);
    t("inv4", "mat4 a = mat4(1.,2.,3.,0.,4.,5.,6.,1.,7.,8.,10.,0.,1.,0.,2.,3.); mat4 b = a * inverse(a); gl_FragColor = vec4(b[0][0]+b[1][1], b[2][2]+b[3][3], b[0][1], b[3][0]+determinant(mat3(2.)));", [2., 2., 0., 8.]);
    t("trig", "gl_FragColor = vec4(sin(1.), cos(2.), tan(.5), atan(1.,-1.));", [1f32.sin(), 2f32.cos(), 0.5f32.tan(), 1f32.atan2(-1.)]);
    t("trig2", "gl_FragColor = vec4(asin(.3), acos(-.8), atan(5.), sin(100.));", [0.3f32.asin(), (-0.8f32).acos(), 5f32.atan(), 100f32.sin()]);
    t("exp", "gl_FragColor = vec4(exp(1.5), log(7.), pow(2.5, 3.3), exp2(-3.5));", [1.5f32.exp(), 7f32.ln(), 2.5f32.powf(3.3), (-3.5f32).exp2()]);
    t("redondeos", "gl_FragColor = vec4(floor(-1.5), ceil(1.2), fract(-0.25), mod(-1., 3.));", [-2., 2., 0.75, 2.]);
    t("geom", "vec3 a = vec3(3.,4.,0.); gl_FragColor = vec4(length(a), dot(a, vec3(1.)), normalize(a).x, cross(vec3(1.,0.,0.), vec3(0.,1.,0.)).z);", [5., 7., 0.6, 1.]);
    t("mix", "gl_FragColor = vec4(mix(1., 3., .5), smoothstep(0., 2., 1.5), clamp(5., 0., 1.), step(.5, .4));", [2., 0.84375, 1., 0.]);
    t("reflejos", "gl_FragColor = vec4(reflect(vec2(1.,-1.), vec2(0.,1.)), refract(vec2(0.,-1.), vec2(0.,1.), .5));", [1., 1., 0., -1.]);
    t2("si", "float x = gl_FragCoord.x; if (x < 1.) gl_FragColor = vec4(1.); else if (gl_FragCoord.y < 1.) gl_FragColor = vec4(2.); else gl_FragColor = vec4(3.);", &[[1.; 4], [2.; 4], [1.; 4], [3.; 4]]);
    t2("bucle", "float s = 0.; for (int i = 0; i < 10; i++) { if (float(i) > gl_FragCoord.x + 3.) break; if (i == 1) continue; s += float(i); } gl_FragColor = vec4(s);", &[[5.; 4], [9.; 4], [5.; 4], [9.; 4]]);
    t("while", "int i = 0; float s = 0.; while (i < 5) { s += 2.; i++; } do { s += 1.; } while (s < 12.5); gl_FragColor = vec4(s, float(i), float(i++), float(i));", [13., 5., 5., 6.]);
    t2("sale antes", "precision highp float; float f(float x) { if (x < 1.) return 7.; for (int i = 0; i < 5; i++) { if (i == 3) return float(i) + x; } return 0.; } void main() { gl_FragColor = vec4(f(gl_FragCoord.x)); }", &[[7.; 4], [4.5; 4], [7.; 4], [4.5; 4]]);
    t2("quita", "if (gl_FragCoord.x < 1.) discard; gl_FragColor = vec4(5.);", &[[-99.; 4], [5.; 4]]);
    t2("vuelve", "gl_FragColor = vec4(1.); if (gl_FragCoord.x < 1.) return; gl_FragColor = vec4(2.);", &[[1.; 4], [2.; 4]]);
    t("listas", "float a[6]; for (int i = 0; i < 6; i++) a[i] = float(i * i); float s = 0.; for (int i = 0; i < 6; i++) s += a[i]; gl_FragColor = vec4(s, a[5], a[2], 0.);", [55., 25., 4., 0.]);
    t("listas de vec", "vec3 a[2]; a[0] = vec3(1.); a[1] = vec3(2., 3., 4.); int k = int(gl_FragCoord.x * .1) + 1; a[k].y += 5.; gl_FragColor = vec4(a[k], a[0].x);", [2., 8., 4., 1.]);
    t("uniform", "uniform vec2 a; uniform float b[3]; uniform mat2 m; void main() { int i = int(gl_FragCoord.y) + 1; gl_FragColor = vec4(a.y, b[0] + b[i], m * vec2(1., 0.)); }".replace("uniform vec2", "precision highp float; uniform vec2").as_str(), [2., 7., 6., 7.]);
    t("struct", "precision highp float; struct L { vec3 c; float k; }; uniform L l[2]; L doble(L x) { x.k *= 2.; return x; } void main() { L q = doble(l[1]); L z = L(vec3(1.), 9.); gl_FragColor = vec4(q.c.x, q.k, l[0].k, z.k); }", [5., 16., 4., 9.]);
    t("out", "precision highp float; void f(in float a, out float b, inout vec2 c) { b = a * 2.; c.y += b; a = 0.; } void main() { float x; vec2 v = vec2(1., 1.); f(3., x, v); f(1., v.x, v); gl_FragColor = vec4(x, v, 0.); }", [6., 1., 9., 0.]);
    t("macros", "#define PI 3.\n#define SQ(x) ((x)*(x))\n#if defined(PI) && !defined(PI_2) && (defined(PI_2) && PI_2 == 0 || 1 == 1)\n#define V SQ(PI + 1.)\n#else\n#define V 0.\n#endif\n#ifdef NO\nerror\n#elif __VERSION__ == 100\nprecision highp float; void main() { gl_FragColor = vec4(V, SQ(SQ(2.)), float(__LINE__), 0.); }\n#endif", [16., 16., 11., 0.]);
    t("es3", "#version 300 es\nprecision highp float; out vec4 o; layout(std140) uniform B { vec2 a; float k[2]; } b; const float W[5] = float[5](1.,2.,3.,4.,5.); void main() { uint u = 5u; int s = 0; switch (int(u)) { case 1: s = 1; case 5: s += 10; case 6: s += 100; break; default: s = -1; } o = vec4(float(s), float((u << 2) | 1u), W[int(gl_FragCoord.x) + 2], b.k[1] + float(W.length())); }", [110., 21., 3., 9.]);
    t2("switch", "#version 300 es\nprecision highp float; out vec4 o; void main() { int k = int(gl_FragCoord.x); float r = 0.; switch (k) { case 0: r = 1.; break; default: r = 5.; } o = vec4(r, k == 1 ? 3. : 4., 0., 0.); }", &[[1., 4., 0., 0.], [5., 3., 0., 0.]]);
    t("derivadas", "gl_FragColor = vec4(dFdx(gl_FragCoord.x * 3.), dFdy(gl_FragCoord.y * 2.), fwidth(gl_FragCoord.x + gl_FragCoord.y), 0.);", [3., 2., 2., 0.]);
    t("paquetes", "#version 300 es\nprecision highp float; out vec4 o; void main() { o = vec4(unpackHalf2x16(packHalf2x16(vec2(1.5, -0.25))), unpackUnorm2x16(packUnorm2x16(vec2(.5, 1.)))); }", [1.5, -0.25, 0.5, 1.]);
    t("global", "precision highp float; float g = 1.; float f() { return g; } void main() { float a = f(); g = 5.; float b = g++; gl_FragColor = vec4(a, b, g, a + (a > 0. ? 1. : 2.)); }", [1., 5., 6., 2.]);
    t("bvec", "bvec3 b = lessThan(vec3(1.,2.,3.), vec3(2.)); gl_FragColor = vec4(float(any(b)), float(all(b)), float(b.x && !b.y), vec3(not(b)).z);", [1., 0., 1., 1.]);
    t("circular", "vec2 z = vec2(0.); float n = 0.; for (int i = 0; i < 50; i++) { z = vec2(z.x*z.x - z.y*z.y, 2.*z.x*z.y) + vec2(.3, .6); if (dot(z, z) > 4.) break; n += 1.; } gl_FragColor = vec4(n);", { let (mut x, mut y, mut n) = (0f32, 0f32, 0f32); for _ in 0..50 { (x, y) = (x * x - y * y + 0.3, 2. * x * y + 0.6); if x * x + y * y > 4. { break; } n += 1.; } [n; 4] });
    for (n, s, w) in [("tipo", "float x = 1; gl_FragColor = vec4(x);", "0:2"), ("nombre", "gl_FragColor = vec4(noexiste);", "noexiste"), ("corta", "gl_FragColor = vec4(1.0;", "0:2"), ("rec", "precision highp float; float f(float x); float f(float x) { return f(x); } void main() { gl_FragColor = vec4(f(1.)); }", "ERROR"), ("infinito", "float x = 0.; while (true) { x += 1.; } gl_FragColor = vec4(x);", "tiempo")] { let f = if s.contains("main") { s.to_string() } else { format!("precision highp float;\nvoid main(){{ {s} }}") }; let e = ev(&f, true, &[]).err(); assert!(e.as_ref().is_some_and(|e| e.contains(w)), "{n}: {e:?}"); }
}
/// Programas hechos para atascar a quien los lea: se rechazan pronto.
#[test] fn programas_trampa() {
    let mut fs = String::from("precision highp float; float f0(float x) { return x + 1.; }"); for i in 1..40 { fs += &format!("float f{i}(float x) {{ return f{}(x) + f{}(x * 2.); }}", i - 1, i - 1); }
    let mut fv = String::from("precision highp float; void f0() {}"); for i in 1..40 { fv += &format!("void f{i}() {{ f{}(); f{}(); }}", i - 1, i - 1); }
    let deep = format!("precision highp float; void main() {{ gl_FragColor = vec4({}1.{}); }}", "(".repeat(100_000), ")".repeat(100_000)); let wide = format!("precision highp float; void main() {{ float a[60000]; int k = int(gl_FragCoord.x); {} gl_FragColor = vec4(a[k]); }}", "a[k] = a[k + 1] + 1.;".repeat(2000)); let loops = format!("precision highp float; void main() {{ float x = 0.; {} gl_FragColor = vec4(x); }}", "for (int i = 0; i < 9; i++) { x += float(i) * x; }".repeat(20_000)); let macros = format!("#define A0 1.\n{}precision highp float; void main() {{ gl_FragColor = vec4(A60); }}", (1..61).map(|i| format!("#define A{i} A{}+A{}\n", i - 1, i - 1)).collect::<String>());
    let blocks = format!("precision highp float; void main() {{ {} {} }}", "{".repeat(100_000), "}".repeat(100_000)); let unary = format!("precision highp float; void main() {{ gl_FragColor = vec4({}1.); }}", "- ".repeat(200_000)); let structs = { let mut s = String::from("precision highp float; struct S0 { vec4 a[1000]; };"); for i in 1..30 { s += &format!("struct S{i} {{ S{} a[1000]; }};", i - 1); } s + "void main() { S29 x; gl_FragColor = vec4(1.); }" };
    for (n, s) in [("dobles", fs + "void main() { gl_FragColor = vec4(f39(1.)); }"), ("vacías", fv + "void main() { f39(); gl_FragColor = vec4(1.); }"), ("hondo", deep), ("listas", wide), ("bucles", loops), ("macros", macros), ("bloques", blocks), ("signos", unary), ("cajas", structs)] { let t = Instant::now(); let e = glsl::compile(&s, true).err(); let d = t.elapsed(); println!("{n}: {d:?} {e:?}"); assert!(e.is_some() && d.as_secs_f32() < 4., "{n}: {d:?} {e:?}"); }
}
/// Lo que las normas de WebGL no dejan pasar, y lo parecido que sí.
#[test] fn programas_estrictos() {
    let ok = |src: &str, frag: bool, two: bool| glsl::build(src, frag, glsl::FIRM | if two { glsl::TWO } else { 0 }).is_ok(); let es3 = |s: &str| ok(&format!("#version 300 es\nprecision highp float; out vec4 o; {s}"), true, true);
    for (src, want) in [("void main() { gl_FragColor = vec4(1.); }", true), ("varying vec2 u; void main() { gl_FragColor = vec4(u, 0., 1.); }", false), ("precision mediump float; varying vec2 u; void main() { gl_FragColor = vec4(u, 0., 1.); }", true), ("precision mediump float; uniform int n; void main() { for (int i = 0; i < n; i++) {} }", false), ("precision mediump float; void main() { for (int i = 0; i < 4; i++) {} }", true), ("void main() { float webgl_x = 1.; }", false), ("void f(struct S { float a; } s) {} void main() {}", false), ("precision mediump float; void main() { gl_FragColor = vec4(dFdx(1.)); }", false)] { assert_eq!(ok(src, true, false), want, "{src}"); }
    // una suma de miles de términos se lee con poca pila; y decir que las dos salidas no varían no es usarlas
    let sum = vec!["1."; 4096].join(" + "); let small = std::thread::Builder::new().stack_size(if cfg!(debug_assertions) { 6 << 20 } else { 2 << 20 }).spawn(move || glsl::build(&format!("precision mediump float; uniform float k; void main() {{ gl_FragColor = vec4(k + {sum}); }}"), true, glsl::FIRM).is_ok()); assert!(small.unwrap().join().unwrap());
    let outs = "precision mediump float; void main() { float a[gl_MaxDrawBuffers - 3]; a[0] = 1.; gl_FragColor = vec4(a[0]); }"; assert_eq!((ok(outs, true, false), ok(outs, true, true)), (false, true)); // en la versión 2 hay cuatro salidas también para los programas antiguos
    assert!(ok("precision mediump float; invariant gl_FragColor; invariant gl_FragData; void main() { gl_FragColor = vec4(1.); }", true, false));
    for (src, want) in [("void main() { const int n = 2; float a[n]; a[0] = 1.; o = vec4(a[0]); }", true), ("void main() { float a[(1, 2)]; a[0] = 1.; o = vec4(a[0]); }", false), ("uniform B { vec4 c; } b[2]; void main() { o = b[1].c; }", true), ("uniform B { vec4 c; } b[0]; void main() { o = vec4(1); }", false)] { assert_eq!(es3(src), want, "{src}"); }
}
