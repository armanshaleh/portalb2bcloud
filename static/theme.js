// Applied before first paint: saved choice wins, otherwise follow the operating system.
try {
  var t = localStorage.getItem("wc-theme");
  if (t === "dark" || (!t && window.matchMedia && matchMedia("(prefers-color-scheme: dark)").matches)) document.documentElement.classList.add("dark");
} catch (e) {}
// Sidebar state and "no transitions while loading" before first paint (no flash, no replayed animation).
try {
  document.documentElement.classList.add("preload");
  if (localStorage.getItem("wc-sidebar") === "collapsed") document.documentElement.classList.add("collapsed");
} catch (e) {}
