// Runs before the first paint (index.html), so the window does not open dark and then turn light. It is a file
// of its own because the app's Content-Security-Policy allows no inline script. Same rules as src/lib/theme.ts.
(function () {
  try {
    var root = document.documentElement;
    var theme = localStorage.getItem("perihub.theme");
    var accent = localStorage.getItem("perihub.accent");
    var corners = localStorage.getItem("perihub.corners");
    var layout = localStorage.getItem("perihub.pageLayout");
    // Linux: the app's answer first (see __PERIHUB_SYSTEM_THEME__ in src/lib/theme.ts), WebKitGTK's matchMedia can be wrong.
    var system = window.__PERIHUB_SYSTEM_THEME__;
    var resolved;
    if (theme === "dark" || theme === "light" || theme === "oled" || theme === "nordic" || theme === "retro") {
      resolved = theme;
    } else {
      var light = system === "light" || (system !== "dark" && !!window.matchMedia && matchMedia("(prefers-color-scheme: light)").matches);
      resolved = light ? "light" : "dark";
    }
    root.dataset.theme = resolved;
    if (accent && /^[a-z]+$/.test(accent)) root.dataset.accent = accent;
    if (corners === "rounded" || corners === "sharp") root.dataset.corners = corners;
    root.dataset.layout = layout === "topbar" ? "topbar" : "sidebar";
  } catch (e) {
    /* storage unavailable: the dark theme */
  }
})();
