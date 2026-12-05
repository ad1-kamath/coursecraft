// CourseCraft: a local SCORM API for an imported page. Every call succeeds and values live
// in memory for the life of the page, so the page never looks for the real LMS.
(function () {
  var data = Object.create(null);
  function get(key) {
    key = String(key);
    return key in data ? String(data[key]) : "";
  }
  function set(key, value) {
    data[String(key)] = String(value);
    return "true";
  }
  function yes() {
    return "true";
  }
  function none() {
    return "0";
  }
  function empty() {
    return "";
  }
  window.API = {
    LMSInitialize: yes,
    LMSFinish: yes,
    LMSGetValue: get,
    LMSSetValue: set,
    LMSCommit: yes,
    LMSGetLastError: none,
    LMSGetErrorString: empty,
    LMSGetDiagnostic: empty
  };
  window.API_1484_11 = {
    Initialize: yes,
    Terminate: yes,
    GetValue: get,
    SetValue: set,
    Commit: yes,
    GetLastError: none,
    GetErrorString: empty,
    GetDiagnostic: empty
  };
})();
