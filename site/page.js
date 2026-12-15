// The language switch for the plain pages (what's new, privacy). Each page
// carries both languages; data-lang marks which is which.

"use strict";

(function () {
  // Same rule as the home page: the saved choice, else the browser's language.
  let lang = navigator.language.toLowerCase().startsWith("th") ? "th" : "en";
  try {
    lang = localStorage.getItem("lang") || lang;
  } catch {}
  const button = document.getElementById("lang");
  function set(next) {
    lang = next;
    document.documentElement.lang = next;
    button.textContent = next === "th" ? "EN" : "ไทย";
    try {
      localStorage.setItem("lang", next);
    } catch {}
  }
  button.addEventListener("click", () => set(lang === "th" ? "en" : "th"));
  set(lang);
})();
