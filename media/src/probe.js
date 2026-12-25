// Opt-in integration probes. Do not persist any wallpaper or queue data.
window.__testObserved = {};
window.addEventListener("load", () => {
  const record = window.__testObserved;
  for (const key of ["habitatFeed","habitatVariety"]) {
    const run = window[key];
    if (typeof run !== "function") continue;
    window[key] = function(...args) {
      const result = run.apply(this,args);
      record[key] = args[0] ?? true;
      return result;
    };
  }
  if (document.title.includes("Shark")) {
    const draw = CanvasRenderingContext2D.prototype.fillText;
    CanvasRenderingContext2D.prototype.fillText = function(glyph,...args) {
      if (glyph === "☀") record.sunGlyph = true;
      return draw.call(this,glyph,...args);
    };
  }
});
