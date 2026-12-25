// Installed in local wallpaper documents before any page scripts run.
(() => {
  if (window.top !== window) return;
  const previous = new Map();
  let revision = 0;
  window.__wallErrors = [];
  window.__wallCalls = [];
  window.__wallPause = paused => {
    try { window.livelyWallpaperPlaybackChanged?.(JSON.stringify({IsPaused: paused})); }
    catch { try { window.livelyWallpaperPlaybackChanged?.({IsPaused: paused}); } catch {} }
  };
  window.__wallApply = (values, action) => {
    const current = ++revision;
    const apply = attempt => {
      if (current !== revision) return;
      if (typeof window.livelyPropertyListener !== "function") {
        if (attempt < 25) setTimeout(() => apply(attempt + 1), 100);
        return;
      }
      const call = (key, value) => {
        try {
          window.livelyPropertyListener(key, value);
          window.__wallCalls.push(key);
          if (window.__wallCalls.length > 64) window.__wallCalls.shift();
          return true;
        } catch (e) {
          if (window.__wallErrors.length < 16) window.__wallErrors.push([key,String(e)]);
          return false;
        }
      };
      for (const [key, value] of Object.entries(values)) {
        if (previous.get(key) !== value && call(key, value)) previous.set(key, value);
      }
      if (action) call(action, true);
    };
    apply(0);
  };
  window.addEventListener('load', () => window.__wallPause(document.hidden));
})();
