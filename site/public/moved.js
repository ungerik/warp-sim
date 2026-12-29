// Leads an old address to the page that has its text now, and keeps what the
// address asked for (?debug=rays). A file of its own, because the host's
// Content-Security-Policy (README.md, "Deploying the site") may refuse a
// script written into a page.
const [page, part] = document.currentScript.dataset.to.split('#');
location.replace(page + location.search + (part ? `#${part}` : ''));
