// Where the person is on the desk in each project, as its address, and the
// project last open: kept in this browser (ADR 0026). Read by web/desk.js,
// and by the page at `/`, which leads there.
const places = {
  LAST: "lightbox-desk-last",
  AT: "lightbox-desk-at-",
  // The address left in `project`; none when storage holds none.
  of(project) {
    try {
      return localStorage.getItem(this.AT + project);
    } catch {
      return null;
    }
  },
  keep(project, address) {
    try {
      localStorage.setItem(this.LAST, project);
      localStorage.setItem(this.AT + project, address);
    } catch {}
  },
  last() {
    try {
      return this.of(localStorage.getItem(this.LAST));
    } catch {
      return null;
    }
  },
};
