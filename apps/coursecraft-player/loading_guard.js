// Until the player removes the loading screen, anything that goes wrong shows
// a readable message and a Reload button instead of a spinner that never stops.
// Once the screen is gone these do nothing (the player has its own error overlay).
(function () {
  var LOAD_TIMEOUT_MS = 45000;
  function fail(message) {
    var overlay = document.getElementById("coursecraft_loading");
    if (!overlay) { return; }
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
    fail("The course is taking too long to load. Check your connection, then reload the page.");
  }, LOAD_TIMEOUT_MS);
})();
