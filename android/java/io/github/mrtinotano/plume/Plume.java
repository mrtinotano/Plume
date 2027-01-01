package io.github.mrtinotano.plume;

import android.app.Activity;
import android.app.DownloadManager;
import android.app.PendingIntent;
import android.app.role.RoleManager;
import android.content.BroadcastReceiver;
import android.content.ClipData;
import android.content.ClipDescription;
import android.content.ClipboardManager;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.content.res.Configuration;
import android.database.Cursor;
import android.hardware.biometrics.BiometricManager;
import android.hardware.biometrics.BiometricPrompt;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.os.PersistableBundle;
import android.print.PageRange;
import android.print.PrintAttributes;
import android.print.PrintDocumentAdapter;
import android.print.PrintDocumentInfo;
import android.print.PrintManager;
import android.provider.OpenableColumns;
import android.text.InputType;
import android.view.InputDevice;
import android.view.KeyCharacterMap;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.SurfaceHolder;
import android.view.SurfaceView;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.view.inputmethod.InputMethodManager;
import android.webkit.MimeTypeMap;
import android.widget.FrameLayout;
import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;

/** La ventana: un lienzo donde pinta el navegador y lo que solo sabe hacer Android (el teclado, el portapapeles, elegir archivos…). */
public class Plume extends Activity implements SurfaceHolder.Callback {
    static volatile Plume yo;
    private static boolean empezado;
    private Lienzo v;
    private FrameLayout marco;
    /** El teclado: 0 fuera, 1 dentro y 2 para algo secreto. */
    private int teclado;
    private boolean entera;
    private static final int PAPEL = 999, ARCHIVOS = 1000;

    private static void avisa(int que, int a, int b, int c, float d, String s) { Nexo.avisa(que, a, b, c, d, s == null ? null : s.getBytes(StandardCharsets.UTF_8)); }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        yo = this;
        if (this instanceof Privada) getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        getWindow().setDecorFitsSystemWindows(false);
        v = new Lienzo();
        v.getHolder().addCallback(this);
        marco = new FrameLayout(this);
        marco.addView(v);
        setContentView(marco);
        marco.setOnApplyWindowInsetsListener((w, i) -> {
            android.graphics.Insets m = i.getInsets(WindowInsets.Type.ime() | (entera ? 0 : WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout()));
            marco.setPadding(m.left, m.top, m.right, m.bottom);
            return WindowInsets.CONSUMED;
        });
        if (Build.VERSION.SDK_INT >= 33) getOnBackInvokedDispatcher().registerOnBackInvokedCallback(0, () -> avisa(20, 0, 0, 0, 0, null));
        noche(getResources().getConfiguration());
        String abrir = direccion(getIntent());
        if (empezado) { if (abrir != null) avisa(19, 0, 0, 0, 0, abrir); return; }
        empezado = true;
        try { if (!instala()) android.system.Os.setenv("NAV_TIENDA", "1", true); } catch (android.system.ErrnoException e) { /* se queda como si no fuera de una tienda */ }
        borra(new File(getCacheDir(), "subidas"));
        byte[] dir = getFilesDir().getPath().getBytes(StandardCharsets.UTF_8), prog = getApplicationInfo().nativeLibraryDir.getBytes(StandardCharsets.UTF_8);
        Nexo.empieza(dir, prog, Locale.getDefault().toLanguageTag().getBytes(StandardCharsets.UTF_8), abrir == null ? null : abrir.getBytes(StandardCharsets.UTF_8), this instanceof Privada);
    }
    @Override protected void onDestroy() { if (yo == this) yo = null; super.onDestroy(); }
    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); String u = direccion(i); if (u != null) avisa(19, 0, 0, 0, 0, u); }
    /** La web que otro programa pide abrir. Nada más que webs: ni archivos ni lo de dentro del navegador. */
    private static String direccion(Intent i) {
        String u = i == null || !Intent.ACTION_VIEW.equals(i.getAction()) ? null : i.getDataString();
        return u != null && (u.regionMatches(true, 0, "http://", 0, 7) || u.regionMatches(true, 0, "https://", 0, 8)) ? u : null;
    }
    @Override protected void onStart() { super.onStart(); avisa(13, 1, 0, 0, 0, null); }
    @Override protected void onStop() { avisa(13, 0, 0, 0, 0, null); super.onStop(); }
    @Override public void onWindowFocusChanged(boolean si) { super.onWindowFocusChanged(si); avisa(12, si ? 1 : 0, 0, 0, 0, null); }
    @Override public void onConfigurationChanged(Configuration c) { super.onConfigurationChanged(c); noche(c); }
    private void noche(Configuration c) { avisa(18, (c.uiMode & Configuration.UI_MODE_NIGHT_MASK) == Configuration.UI_MODE_NIGHT_YES ? 1 : 0, 0, 0, 0, null); }
    @Override @SuppressWarnings("deprecation") public void onBackPressed() { avisa(20, 0, 0, 0, 0, null); }

    // ---------- el lienzo ----------
    @Override public void surfaceCreated(SurfaceHolder h) {}
    @Override public void surfaceChanged(SurfaceHolder h, int f, int w, int a) { Nexo.lienzo(h.getSurface(), w, a, getResources().getDisplayMetrics().density); }
    @Override public void surfaceDestroyed(SurfaceHolder h) { Nexo.lienzo(null, 0, 0, 0); }

    // ---------- lo que pide el navegador ----------
    void haz(int que, int n, String t) {
        switch (que) {
            case 1: setTitle(t); break;
            case 3: case 4: {
                ClipData c = ClipData.newPlainText("", t);
                if (que == 4) { PersistableBundle b = new PersistableBundle(); b.putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true); c.getDescription().setExtras(b); }
                getSystemService(ClipboardManager.class).setPrimaryClip(c);
                break;
            }
            case 5: pega(); break;
            case 6: {
                entera = n != 0;
                WindowInsetsController c = getWindow().getInsetsController();
                if (c != null) { c.setSystemBarsBehavior(WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE); if (entera) c.hide(WindowInsets.Type.systemBars()); else c.show(WindowInsets.Type.systemBars()); }
                marco.requestApplyInsets();
                break;
            }
            case 7: if (n != 0) v.requestPointerCapture(); else v.releasePointerCapture(); break;
            case 9: {
                teclado = n;
                InputMethodManager m = getSystemService(InputMethodManager.class);
                if (n > 0) { v.requestFocus(); m.restartInput(v); m.showSoftInput(v, 0); } else { m.hideSoftInputFromWindow(v.getWindowToken(), 0); m.restartInput(v); }
                break;
            }
            case 11: finishAndRemoveTask(); System.exit(0); break;
            case 12: moveTaskToBack(true); break;
            case 13: elige(n, t.split("\n", 3)); break;
            case 14: demuestra(n, t); break;
            case 15: imprime(new File(t)); break;
            case 16: lanza(new Intent(DownloadManager.ACTION_VIEW_DOWNLOADS), -1); break;
            case 17:
                if (n == 1) { RoleManager r = getSystemService(RoleManager.class); if (r.isRoleAvailable(RoleManager.ROLE_BROWSER)) lanza(r.createRequestRoleIntent(RoleManager.ROLE_BROWSER), PAPEL); }
                else if (n == 5) lanza(new Intent(this, Privada.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), -1);
                break;
            case 18: pone(n, t.split("\n", 2)); break;
            default: break;
        }
    }
    private boolean lanza(Intent i, int n) { try { if (n < 0) startActivity(i); else startActivityForResult(i, n); return true; } catch (RuntimeException e) { return false; } }

    // ---------- la versión nueva ----------
    /** ¿Puede poner aplicaciones? La de Google Play no lleva ese permiso: a ella la cambia la tienda. */
    private boolean instala() {
        try { String[] l = getPackageManager().getPackageInfo(getPackageName(), android.content.pm.PackageManager.GET_PERMISSIONS).requestedPermissions; return l != null && java.util.Arrays.asList(l).contains("android.permission.REQUEST_INSTALL_PACKAGES"); } catch (android.content.pm.PackageManager.NameNotFoundException e) { return false; }
    }
    /** La versión nueva, que ya viene comprobada: la pone Android, después de preguntar y de comprobar otra vez que es de quien hizo esta. */
    private void pone(int n, String[] t) {
        new Thread(() -> {
            try {
                PackageInstaller p = getPackageManager().getPackageInstaller();
                PackageInstaller.SessionParams q = new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                q.setAppPackageName(getPackageName());
                try (PackageInstaller.Session s = p.openSession(p.createSession(q)); FileInputStream e = new FileInputStream(t[1])) {
                    e.getChannel().position(Long.parseLong(t[0]));
                    try (OutputStream o = s.openWrite("plume", 0, -1)) { copia(e, o, 64 << 20); s.fsync(o); }
                    s.commit(PendingIntent.getBroadcast(this, 0, new Intent(this, Pone.class), PendingIntent.FLAG_UPDATE_CURRENT | (Build.VERSION.SDK_INT >= 31 ? PendingIntent.FLAG_MUTABLE : 0)).getIntentSender());
                }
                avisa(21, n, 0, 0, 0, "");
            } catch (IOException | RuntimeException e) { android.util.Log.w("Plume", e); avisa(21, n, 0, 0, 0, "mal"); }
        }).start();
    }
    /** Lo que contesta Android: que falta que la persona diga que sí. Cómo ha ido lo enseña él. */
    public static final class Pone extends BroadcastReceiver {
        @Override @SuppressWarnings("deprecation") public void onReceive(Context c, Intent i) {
            if (i.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE) != PackageInstaller.STATUS_PENDING_USER_ACTION) return;
            Intent p = i.getParcelableExtra(Intent.EXTRA_INTENT); Plume v = yo;
            if (p != null) try { (v != null ? v : c).startActivity(p.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)); } catch (RuntimeException e) { /* se queda la de antes */ }
        }
    }

    private void pega() {
        ClipData c = getSystemService(ClipboardManager.class).getPrimaryClip();
        if (c == null || c.getItemCount() == 0) return;
        ClipData.Item i = c.getItemAt(0);
        Uri u = i.getUri();
        String tipo = u == null ? null : getContentResolver().getType(u);
        if (tipo == null || !tipo.startsWith("image/")) { CharSequence s = i.coerceToText(this); if (s != null && s.length() > 0) avisa(10, 0, 0, 0, 0, s.toString()); return; }
        new Thread(() -> { try (InputStream e = getContentResolver().openInputStream(u)) { ByteArrayOutputStream o = new ByteArrayOutputStream(); copia(e, o, 32 << 20); Nexo.avisa(11, 0, 0, 0, 0, o.toByteArray()); } catch (IOException | RuntimeException e) { /* no se puede leer: no se pega */ } }).start();
    }
    private static void copia(InputStream e, OutputStream o, long tope) throws IOException { byte[] b = new byte[64 << 10]; for (int n; (n = e.read(b)) > 0; ) { tope -= n; if (tope < 0) throw new IOException(); o.write(b, 0, n); } }

    private static void borra(File f) { File[] l = f.listFiles(); if (l != null) for (File x : l) borra(x); f.delete(); }
    private void elige(int n, String[] t) {
        Intent i = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, t[0].equals("1"));
        List<String> l = new ArrayList<>();
        for (String s : t.length > 1 ? t[1].split(";") : new String[0]) { String m = MimeTypeMap.getSingleton().getMimeTypeFromExtension(s.replace("*.", "").toLowerCase(Locale.ROOT)); if (m == null) { l.clear(); break; } if (!l.contains(m)) l.add(m); }
        i.setType(l.size() == 1 ? l.get(0) : "*/*");
        if (l.size() > 1) i.putExtra(Intent.EXTRA_MIME_TYPES, l.toArray(new String[0]));
        if (!lanza(i, ARCHIVOS + n)) avisa(21, n, 0, 0, 0, "");
    }
    @Override protected void onActivityResult(int n, int r, Intent i) {
        super.onActivityResult(n, r, i);
        if (n < ARCHIVOS) return;
        List<Uri> l = new ArrayList<>();
        if (r == RESULT_OK && i != null) { ClipData c = i.getClipData(); if (c != null) for (int k = 0; k < c.getItemCount(); k++) l.add(c.getItemAt(k).getUri()); else if (i.getData() != null) l.add(i.getData()); }
        // Se copian aquí dentro: lo que da Android no es un archivo, y a la web solo se le pasa lo que la persona ha elegido.
        new Thread(() -> {
            StringBuilder o = new StringBuilder();
            for (Uri u : l) try (InputStream e = getContentResolver().openInputStream(u)) {
                File d = new File(getCacheDir(), "subidas/" + System.nanoTime());
                if (!d.mkdirs()) continue;
                File f = new File(d, nombre(u));
                try (FileOutputStream s = new FileOutputStream(f)) { copia(e, s, 4L << 30); }
                if (o.length() > 0) o.append('\0');
                o.append(f.getPath());
            } catch (IOException | RuntimeException e) { /* ese no se puede leer */ }
            avisa(21, n - ARCHIVOS, 0, 0, 0, o.toString());
        }).start();
    }
    private String nombre(Uri u) {
        String s = null;
        try (Cursor c = getContentResolver().query(u, new String[] {OpenableColumns.DISPLAY_NAME}, null, null, null)) { if (c != null && c.moveToFirst()) s = c.getString(0); }
        s = s == null ? "" : s.replaceAll("[/\\\\\\x00-\\x1f]", "_");
        return s.isEmpty() || s.startsWith(".") ? "archivo" + s : s;
    }

    private void demuestra(int n, String titulo) {
        try {
            new BiometricPrompt.Builder(this).setTitle(titulo).setAllowedAuthenticators(BiometricManager.Authenticators.BIOMETRIC_STRONG | BiometricManager.Authenticators.DEVICE_CREDENTIAL).build()
                .authenticate(new CancellationSignal(), getMainExecutor(), new BiometricPrompt.AuthenticationCallback() {
                    @Override public void onAuthenticationSucceeded(BiometricPrompt.AuthenticationResult r) { avisa(21, n, 0, 0, 0, "1"); }
                    @Override public void onAuthenticationError(int c, CharSequence s) { avisa(21, n, 0, 0, 0, "0"); }
                });
        } catch (RuntimeException e) { avisa(21, n, 0, 0, 0, "0"); }
    }

    private void imprime(File f) {
        String nombre = f.getName();
        getSystemService(PrintManager.class).print(nombre, new PrintDocumentAdapter() {
            @Override public void onLayout(PrintAttributes a, PrintAttributes b, CancellationSignal s, LayoutResultCallback c, Bundle x) { c.onLayoutFinished(new PrintDocumentInfo.Builder(nombre).setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build(), false); }
            @Override public void onWrite(PageRange[] p, ParcelFileDescriptor d, CancellationSignal s, WriteResultCallback c) { try (FileInputStream e = new FileInputStream(f); FileOutputStream o = new FileOutputStream(d.getFileDescriptor())) { copia(e, o, 1L << 30); c.onWriteFinished(new PageRange[] {PageRange.ALL_PAGES}); } catch (IOException e) { c.onWriteFailed(null); } }
            @Override public void onFinish() { f.delete(); }
        }, null);
    }

    // ---------- teclas, dedos y ratón ----------
    private static int mods(int m) { return ((m & KeyEvent.META_CTRL_ON) != 0 ? 1 : 0) | ((m & KeyEvent.META_ALT_ON) != 0 ? 2 : 0) | ((m & KeyEvent.META_SHIFT_ON) != 0 ? 4 : 0); }
    /** El número de la tecla en la web (`keyCode`). Cero: no tiene, pero puede escribir algo. */
    private static int tecla(int k) {
        if (k >= KeyEvent.KEYCODE_0 && k <= KeyEvent.KEYCODE_9) return 48 + k - KeyEvent.KEYCODE_0;
        if (k >= KeyEvent.KEYCODE_A && k <= KeyEvent.KEYCODE_Z) return 65 + k - KeyEvent.KEYCODE_A;
        if (k >= KeyEvent.KEYCODE_F1 && k <= KeyEvent.KEYCODE_F12) return 112 + k - KeyEvent.KEYCODE_F1;
        switch (k) {
            case KeyEvent.KEYCODE_DEL: return 8; case KeyEvent.KEYCODE_TAB: return 9; case KeyEvent.KEYCODE_ENTER: case KeyEvent.KEYCODE_NUMPAD_ENTER: case KeyEvent.KEYCODE_DPAD_CENTER: return 13;
            case KeyEvent.KEYCODE_SHIFT_LEFT: case KeyEvent.KEYCODE_SHIFT_RIGHT: return 16; case KeyEvent.KEYCODE_CTRL_LEFT: case KeyEvent.KEYCODE_CTRL_RIGHT: return 17; case KeyEvent.KEYCODE_ESCAPE: return 27; case KeyEvent.KEYCODE_SPACE: return 32;
            case KeyEvent.KEYCODE_PAGE_UP: return 33; case KeyEvent.KEYCODE_PAGE_DOWN: return 34; case KeyEvent.KEYCODE_MOVE_END: return 35; case KeyEvent.KEYCODE_MOVE_HOME: return 36;
            case KeyEvent.KEYCODE_DPAD_LEFT: return 37; case KeyEvent.KEYCODE_DPAD_UP: return 38; case KeyEvent.KEYCODE_DPAD_RIGHT: return 39; case KeyEvent.KEYCODE_DPAD_DOWN: return 40; case KeyEvent.KEYCODE_FORWARD_DEL: return 46;
            case KeyEvent.KEYCODE_PLUS: case KeyEvent.KEYCODE_NUMPAD_ADD: return 187; case KeyEvent.KEYCODE_MINUS: case KeyEvent.KEYCODE_NUMPAD_SUBTRACT: return 189; default: return 0;
        }
    }

    private final class Lienzo extends SurfaceView {
        private int acento, botones;
        Lienzo() { super(Plume.this); setFocusable(true); setFocusableInTouchMode(true); }

        private boolean pulsa(int k, KeyEvent e, int como) {
            if (e.isSystem()) return false;
            int n = tecla(k), u = e.getUnicodeChar(e.getMetaState() & ~KeyEvent.META_CTRL_MASK);
            String s = null;
            if (como < 2 && u != 0) {
                if ((u & KeyCharacterMap.COMBINING_ACCENT) != 0) { acento = u & KeyCharacterMap.COMBINING_ACCENT_MASK; return true; }
                if (acento != 0) { int j = KeyCharacterMap.getDeadChar(acento, u); if (j != 0) u = j; acento = 0; }
                s = new String(Character.toChars(u));
            }
            if (n == 0 && s == null) return false;
            avisa(7, n, como, mods(e.getMetaState()), 0, n == 8 || n == 9 || n == 13 || n == 27 ? null : s);
            return true;
        }
        @Override public boolean onKeyDown(int k, KeyEvent e) { return pulsa(k, e, e.getRepeatCount() > 0 ? 1 : 0) || super.onKeyDown(k, e); }
        @Override public boolean onKeyUp(int k, KeyEvent e) { return pulsa(k, e, 2) || super.onKeyUp(k, e); }
        @Override public boolean onKeyMultiple(int k, int n, KeyEvent e) { String s = e.getCharacters(); if (s == null) return false; avisa(8, 1, 0, 0, 0, s); return true; }

        private int boton(int b) { return (b & MotionEvent.BUTTON_SECONDARY) != 0 ? 2 : (b & MotionEvent.BUTTON_TERTIARY) != 0 ? 1 : 0; }
        @Override public boolean onTouchEvent(MotionEvent e) {
            int a = e.getActionMasked(), i = e.getActionIndex();
            if (e.isFromSource(InputDevice.SOURCE_MOUSE) && e.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE) {
                int x = (int) e.getX(), y = (int) e.getY(), m = mods(e.getMetaState()) << 8;
                if (a == MotionEvent.ACTION_DOWN) { botones = e.getButtonState(); avisa(4, x, y, boton(botones) | m, 0, null); } else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL) avisa(5, x, y, boton(botones) | m, 0, null); else if (a == MotionEvent.ACTION_MOVE) avisa(2, x, y, 0, 0, null);
                return true;
            }
            switch (a) {
                case MotionEvent.ACTION_DOWN: case MotionEvent.ACTION_POINTER_DOWN: dedo(e, i, 0); break;
                case MotionEvent.ACTION_MOVE: for (int k = 0; k < e.getPointerCount(); k++) dedo(e, k, 1); break;
                case MotionEvent.ACTION_UP: case MotionEvent.ACTION_POINTER_UP: dedo(e, i, 2); break;
                case MotionEvent.ACTION_CANCEL: for (int k = 0; k < e.getPointerCount(); k++) dedo(e, k, 3); break;
                default: break;
            }
            return true;
        }
        private void dedo(MotionEvent e, int k, int como) { avisa(17, (int) e.getX(k), (int) e.getY(k), como | e.getPointerId(k) << 8, 0, null); }
        @Override public boolean onGenericMotionEvent(MotionEvent e) {
            if (!e.isFromSource(InputDevice.SOURCE_CLASS_POINTER)) return super.onGenericMotionEvent(e);
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_HOVER_MOVE || a == MotionEvent.ACTION_HOVER_ENTER) avisa(2, (int) e.getX(), (int) e.getY(), 0, 0, null);
            else if (a == MotionEvent.ACTION_HOVER_EXIT) avisa(3, 0, 0, 0, 0, null);
            else if (a == MotionEvent.ACTION_SCROLL) { float d = e.getAxisValue(MotionEvent.AXIS_VSCROLL), h = e.getAxisValue(MotionEvent.AXIS_HSCROLL); int m = mods(e.getMetaState()); if (d != 0) avisa(6, 0, 0, m, d * 120, null); if (h != 0) avisa(6, 0, 0, m | 4, -h * 120, null); }
            else return super.onGenericMotionEvent(e);
            return true;
        }
        @Override public boolean onCapturedPointerEvent(MotionEvent e) {
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_MOVE) avisa(15, (int) e.getX(), (int) e.getY(), 0, 0, null);
            else if (a == MotionEvent.ACTION_DOWN) { botones = e.getButtonState(); avisa(4, getWidth() / 2, getHeight() / 2, boton(botones), 0, null); } else if (a == MotionEvent.ACTION_UP) avisa(5, getWidth() / 2, getHeight() / 2, boton(botones), 0, null);
            return true;
        }

        // ---------- el teclado de la pantalla ----------
        @Override public boolean onCheckIsTextEditor() { return teclado > 0; }
        @Override public InputConnection onCreateInputConnection(EditorInfo e) {
            if (teclado == 0) return null;
            e.inputType = InputType.TYPE_CLASS_TEXT | (teclado == 2 ? InputType.TYPE_TEXT_VARIATION_WEB_PASSWORD : InputType.TYPE_TEXT_VARIATION_WEB_EDIT_TEXT);
            e.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_ACTION_GO | (Plume.this instanceof Privada || teclado == 2 ? EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING : 0);
            return new Escritura();
        }
        /** Lo que va haciendo el teclado. Guarda una copia de lo escrito desde que se abrió, que es lo que él mira para sugerir. */
        private final class Escritura extends BaseInputConnection {
            /** Lo que aún está componiendo. */
            private String medias = "";
            Escritura() { super(Lienzo.this, true); }
            @Override public boolean commitText(CharSequence t, int c) { medias = ""; String s = t.toString(); if (s.equals("\n")) intro(); else avisa(8, 1, 0, 0, 0, s); return super.commitText(t, c); }
            @Override public boolean setComposingText(CharSequence t, int c) { medias = t.toString(); avisa(8, 0, 0, 0, 0, medias); return super.setComposingText(t, c); }
            @Override public boolean finishComposingText() { if (!medias.isEmpty()) { avisa(8, 1, 0, 0, 0, medias); medias = ""; } return super.finishComposingText(); }
            @Override public boolean setComposingRegion(int a, int b) {
                // Volver a componer una palabra ya escrita: solo si es la de justo antes del cursor.
                android.text.Editable e = getEditable();
                int i = Math.max(0, Math.min(a, b)), f = Math.min(e.length(), Math.max(a, b));
                if (i >= f || f != android.text.Selection.getSelectionEnd(e) || !medias.isEmpty()) return false;
                medias = e.subSequence(i, f).toString();
                avisa(9, medias.codePointCount(0, medias.length()), 0, 0, 0, null);
                avisa(8, 0, 0, 0, 0, medias);
                return super.setComposingRegion(a, b);
            }
            @Override public boolean deleteSurroundingText(int a, int d) { finishComposingText(); if (a > 0) avisa(9, a, 0, 0, 0, null); return super.deleteSurroundingText(a, d); }
            @Override public boolean deleteSurroundingTextInCodePoints(int a, int d) { finishComposingText(); if (a > 0) avisa(9, a, 0, 0, 0, null); return super.deleteSurroundingTextInCodePoints(a, d); }
            @Override public boolean performEditorAction(int a) { finishComposingText(); intro(); return true; }
            @Override public boolean performContextMenuAction(int id) { if (id == android.R.id.paste) pega(); else { int n = id == android.R.id.copy ? 'C' : id == android.R.id.cut ? 'X' : id == android.R.id.selectAll ? 'A' : 0; if (n > 0) { avisa(7, n, 0, 1, 0, null); avisa(7, n, 2, 1, 0, null); } } return true; }
            private void intro() { avisa(7, 13, 0, 0, 0, null); avisa(7, 13, 2, 0, 0, null); }
        }
    }
}
