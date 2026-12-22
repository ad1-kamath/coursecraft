// Until the player removes the loading screen, anything that goes wrong shows
// a readable message and a Reload button instead of a spinner that never stops.
// Once the screen is gone these do nothing (the player has its own error overlay).
// The first failure shown wins: a later timeout must never replace an earlier,
// more exact message (for example that this browser has no WebGL).
(function () {
  var LOAD_TIMEOUT_MS = 90000;
  var shown = false;
  function fail(message) {
    if (shown) { return; }
    var overlay = document.getElementById("coursecraft_loading");
    if (!overlay) { return; }
    if (overlay.classList && overlay.classList.contains("cc-failed")) {
      shown = true;
      return;
    }
    shown = true;
    var text = document.getElementById("coursecraft_loading_text");
    if (text) { text.textContent = message; }
    overlay.className = "cc-failed";
    overlay.setAttribute("role", "alert");
  }
  window.addEventListener("error", function () {
    fail("Something went wrong while loading the course. Reload the page to try again.");
  });
  window.addEventListener("unhandledrejection", function () {
    fail("Something went wrong while loading the course. Reload the page to try again.");
  });
  var reload = document.getElementById("coursecraft_loading_reload");
  if (reload) { reload.addEventListener("click", function () { location.reload(); }); }
  window.setTimeout(function () {
    fail("The course is taking too long to load. Reload the page to try again.");
  }, LOAD_TIMEOUT_MS);
})();
