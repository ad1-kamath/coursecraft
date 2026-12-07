# Static host page for the scorm-again stage of `cargo xtask lms-conformance`.
# scorm-again (MIT, https://github.com/jcputney/scorm-again) is an independent
# SCORM 1.2 / 2004 runtime. The file is pinned by version and checksum.
FROM nginx:1.29-alpine
ADD --checksum=sha256:d208e2ad7775bae0314dfcd1244920891c8cc9b0840e201d4366a750a583720d \
    https://cdn.jsdelivr.net/npm/scorm-again@3.6.0/dist/scorm-again.min.js \
    /usr/share/nginx/html/scorm-again.min.js
RUN chmod 644 /usr/share/nginx/html/scorm-again.min.js
COPY index.html /usr/share/nginx/html/index.html
