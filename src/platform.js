// Private windows may refuse storage; the app works without it.
export const load = (key) => {
  try {
    return localStorage.getItem(key) ?? undefined;
  } catch {}
};
export const save = (key, value) => {
  try {
    localStorage.setItem(key, value);
  } catch {}
};

export const link = () => location.hash || undefined;
export const setLink = (fragment) => {
  try {
    history.replaceState(null, "", fragment); // Safari throws when called too often.
  } catch {}
};
export const ready = () => document.getElementById("boot")?.remove();

export const hasEyedropper = () => "EyeDropper" in window;
export const eyedrop = async () => (await new EyeDropper().open()).sRGBHex; // Escape rejects.

export const copy = async (text) => {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // No clipboard API outside https.
    const area = document.createElement("textarea");
    const focused = document.activeElement;
    area.value = text;
    area.style.cssText = "position:fixed;opacity:0";
    document.body.append(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    focused?.focus?.();
    return ok;
  }
};

export const paste = async () => navigator.clipboard.readText();

export const choose = () =>
  new Promise((resolve) => {
    const input = document.createElement("input");
    input.type = "file";
    input.accept = "image/*";
    input.onchange = () => resolve(input.files[0] ?? null);
    input.oncancel = () => resolve(null);
    input.click();
  });

// An <img> decodes everything the browser can show, SVG included, upright per its EXIF, and
// keeps image codecs out of the wasm.
export const rasterize = async (file, max) => {
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.src = url;
    await img.decode();
    const w = img.naturalWidth || 512;
    const h = img.naturalHeight || 512;
    const k = Math.min(1, max / Math.max(w, h));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(w * k));
    canvas.height = Math.max(1, Math.round(h * k));
    const ctx = canvas.getContext("2d", { willReadFrequently: true });
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
    return [canvas.width, canvas.height, new Uint8Array(data.buffer)];
  } finally {
    URL.revokeObjectURL(url);
  }
};

// GPUI keeps drops to itself and sends pastes only to a focused text input, so both are caught
// on their way down to it. `on` returns whether the app took the event.
export const watch = (on) => {
  const listen = (kind, f) => addEventListener(kind, f, { capture: true });
  let over = false;
  const hover = (now) => {
    if (now !== over) on("hover", (over = now));
  };
  listen("dragover", (e) => {
    e.preventDefault();
    hover(e.dataTransfer.types.includes("Files"));
  });
  listen("dragleave", (e) => e.relatedTarget ?? hover(false));
  listen("drop", (e) => {
    e.preventDefault();
    hover(false);
    const file = e.dataTransfer.files[0];
    if (file) on("file", file);
  });
  listen("paste", (e) => {
    const file = [...e.clipboardData.files].find((f) => f.type.startsWith("image/"));
    const text = e.clipboardData.getData("text/plain");
    if (file ? on("file", file) : text && on("text", text)) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  });
  listen("hashchange", () => on("link", location.hash));
};

// GPUI turns a finger into axis-locked scroll steps whenever it reads the touch as a pan, so the
// app asks here where the finger really is, in the same units GPUI uses: CSS pixels from the
// canvas corner.
let finger = null;
for (const kind of ["pointerdown", "pointermove", "pointerup"]) {
  addEventListener(
    kind,
    (e) => {
      if (e.pointerType === "touch" && e.isPrimary && e.target instanceof HTMLCanvasElement) {
        finger = [e.offsetX, e.offsetY];
      }
    },
    { capture: true, passive: true },
  );
}
export const touch = () => finger;
