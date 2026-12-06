// Each time in the reader's own zone.
for (const time of document.querySelectorAll("time[data-epoch]")) {
  time.textContent = new Date(Number(time.dataset.epoch) * 1000).toLocaleString();
}

// The comparison's overlay: this version faded, each pixel that differs
// from the baseline's in the pencil.
const load = (src) =>
  new Promise((done, failed) => {
    const image = new Image();
    image.onload = () => done(image);
    image.onerror = failed;
    image.src = src;
  });

// The pencil, the page's accent: page.css's token, as red, green, blue.
const pencil = () => {
  const hex = getComputedStyle(document.documentElement).getPropertyValue("--pencil").trim();
  return [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16));
};

for (const canvas of document.querySelectorAll("canvas[data-new]")) {
  Promise.all([load(canvas.dataset.base), load(canvas.dataset.new)]).then(([base, now]) => {
    const width = Math.max(base.naturalWidth, now.naturalWidth);
    const height = Math.max(base.naturalHeight, now.naturalHeight);
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    const sample = (image) => {
      context.clearRect(0, 0, width, height);
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height);
    };
    const a = sample(base).data;
    const overlay = sample(now);
    const b = overlay.data;
    const marked = pencil();
    let differ = 0;
    for (let i = 0; i < a.length; i += 4) {
      const same = a[i] === b[i] && a[i + 1] === b[i + 1] && a[i + 2] === b[i + 2] && a[i + 3] === b[i + 3];
      if (same) {
        const grey = 255 - (255 - (b[i] + b[i + 1] + b[i + 2]) / 3) * 0.3;
        b.set([grey, grey, grey, 255], i);
      } else {
        differ += 1;
        b.set([...marked, 255], i);
      }
    }
    context.putImageData(overlay, 0, 0);
    const said = document.querySelector("output[for=diff]");
    if (said) said.textContent = `${differ} of ${width * height} pixels differ.`;
  });
}

// A command's Request posted to the pages' own path (a browser speaks
// only to the pages): `done` on success, else what went wrong in `said`.
const post = async (path, request, said, failed, done) => {
  try {
    const response = await fetch(path, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(request),
    });
    const answer = await response.json();
    if (!response.ok) {
      said.textContent = answer.error || `refused: ${response.status}`;
      return;
    }
    done();
  } catch (error) {
    said.textContent = `${failed}: ${error}`;
  }
};

// The comparison's scale: each picture fitted to its column's width, or
// at its actual pixels; the choice kept in this browser.
const zoom = document.querySelector("button.zoom");
if (zoom) {
  const pair = document.querySelector(".pair");
  const show = (actual) => {
    pair.classList.toggle("actual", actual);
    zoom.setAttribute("aria-pressed", String(actual));
  };
  try {
    show(localStorage.getItem("lightbox-zoom") === "actual");
  } catch {}
  zoom.addEventListener("click", () => {
    const actual = !pair.classList.contains("actual");
    show(actual);
    try {
      localStorage.setItem("lightbox-zoom", actual ? "actual" : "fit");
    } catch {}
  });
}

// The review being written: kept in this browser until it is submitted,
// one per batch (a comparison page reached from a batch carries
// `?batch=<id>`) and one for versions reviewed on their own.
const section = document.querySelector("section#review");
if (section) {
  const batch = Number(section.dataset.batch || new URLSearchParams(location.search).get("batch")) || null;
  const key = `lightbox-review-${batch ?? "own"}`;
  const empty = () => ({ batch, summary: "", images: {} });
  const restore = () => {
    try {
      return JSON.parse(localStorage.getItem(key)) || empty();
    } catch {
      return empty();
    }
  };
  let draft = restore();
  const save = () => {
    try {
      localStorage.setItem(key, JSON.stringify(draft));
    } catch {}
  };
  const judged = (image, version) =>
    (draft.images[`${image}:${version}`] ??= { image, version, verdict: null, comments: [] });

  for (const select of document.querySelectorAll("select.verdict")) {
    const { image, version } = select.dataset;
    select.value = draft.images[`${image}:${version}`]?.verdict ?? "";
    select.addEventListener("change", () => {
      judged(Number(image), Number(version)).verdict = select.value || null;
      save();
    });
  }

  const summary = section.querySelector("textarea[name=summary]");
  summary.value = draft.summary;
  summary.addEventListener("input", () => {
    draft.summary = summary.value;
    save();
  });

  const drafted = section.querySelector("output.drafted");
  if (drafted) {
    const count = Object.values(draft.images).reduce((sum, one) => sum + one.comments.length, 0);
    if (count) drafted.textContent = `${count} comment${count === 1 ? "" : "s"} written so far.`;
  }

  // The comparison page: comments on this version, a drag a region and a
  // click a point, in the image's own pixels at whatever scale it is shown;
  // each comment written in a box beside its mark, never a browser dialog.
  const area = document.querySelector(".annotate");
  if (area) {
    const image = Number(section.dataset.image);
    const version = Number(section.dataset.version);
    const width = Number(section.dataset.width);
    const height = Number(section.dataset.height);
    const list = section.querySelector("ol.draft");
    const picture = area.querySelector("img");
    const comments = () => judged(image, version).comments;
    // A press that moves less than this many screen pixels is a click.
    const still = 4;
    const pixel = (event) => {
      const box = picture.getBoundingClientRect();
      const x = Math.floor(((event.clientX - box.left) / box.width) * width);
      const y = Math.floor(((event.clientY - box.top) / box.height) * height);
      return [Math.min(Math.max(x, 0), width - 1), Math.min(Math.max(y, 0), height - 1)];
    };
    const region = ([x0, y0], [x1, y1]) => ({
      shape: "region",
      x: Math.min(x0, x1),
      y: Math.min(y0, y1),
      width: Math.abs(x1 - x0) + 1,
      height: Math.abs(y1 - y0) + 1,
    });
    const percent = (part, whole) => `${(part * 100) / whole}%`;
    const place = (mark, geometry) => {
      mark.style.left = percent(geometry.x, width);
      mark.style.top = percent(geometry.y, height);
      mark.style.width = geometry.shape === "region" ? percent(geometry.width, width) : "";
      mark.style.height = geometry.shape === "region" ? percent(geometry.height, height) : "";
    };
    const where = ({ shape, x, y, width: across, height: down }) =>
      shape === "point" ? `(${x}, ${y})` : `(${x}, ${y}), ${across}×${down}`;
    const button = (text, type = "button") => {
      const made = document.createElement("button");
      made.type = type;
      made.textContent = text;
      return made;
    };

    // The comment being written: its form, its mark's geometry, the index
    // of the comment edited (null for a new one), and the mark drawn for a
    // new one.
    let open = null;
    const close = () => {
      open?.form.remove();
      open?.live?.remove();
      open = null;
    };
    // The written text kept (a new comment, or an edit), the form closed;
    // nothing typed (or nothing changed) only closes it.
    const commit = () => {
      const text = open.form.elements.text.value.trim();
      if (text && text !== open.text) {
        if (open.index === null) comments().push({ geometry: open.geometry, text });
        else comments()[open.index].text = text;
        save();
      }
      close();
      draw();
    };
    // The form beside its mark: under it, else over it, else at the
    // picture's foot, and never past the picture's sides.
    const position = () => {
      if (!open) return;
      const { form, geometry } = open;
      const gap = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--space-2"));
      const across = picture.clientWidth / width;
      const down = picture.clientHeight / height;
      const left = geometry.x * across;
      const top = geometry.y * down;
      const bottom = top + (geometry.height ?? 0) * down;
      let at = bottom + gap;
      if (at + form.offsetHeight > picture.clientHeight) at = top - gap - form.offsetHeight;
      if (at < 0) at = Math.max(0, picture.clientHeight - form.offsetHeight);
      form.style.left = `${Math.max(0, Math.min(left, picture.clientWidth - form.offsetWidth))}px`;
      form.style.top = `${at}px`;
    };
    new ResizeObserver(position).observe(picture);
    const compose = (geometry, index, live = null) => {
      close();
      const form = document.createElement("form");
      form.className = "composer";
      const field = document.createElement("textarea");
      field.name = "text";
      field.rows = 3;
      field.placeholder = geometry.shape === "point" ? "A comment on this point" : "A comment on this region";
      field.setAttribute("aria-label", field.placeholder);
      const text = index === null ? "" : comments()[index].text;
      field.value = text;
      const actions = document.createElement("p");
      const cancel = button("Cancel");
      actions.append(button("Save", "submit"), cancel);
      if (index !== null) {
        const remove = button("Remove");
        remove.addEventListener("click", () => {
          comments().splice(index, 1);
          save();
          close();
          draw();
        });
        actions.append(remove);
      }
      form.append(field, actions);
      area.append(form);
      open = { form, geometry, index, text, live };
      position();
      field.focus();
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        commit();
      });
      cancel.addEventListener("click", close);
      field.addEventListener("keydown", (event) => {
        if (event.key === "Escape") {
          event.preventDefault();
          close();
        } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
          event.preventDefault();
          commit();
        }
      });
    };
    // A press outside the form ends it: what was typed is kept, an empty
    // one is discarded.
    document.addEventListener(
      "pointerdown",
      (event) => {
        if (open && !open.form.contains(event.target)) commit();
      },
      true,
    );

    const draw = () => {
      for (const old of area.querySelectorAll(".mark.drafted")) old.remove();
      list.replaceChildren();
      comments().forEach((comment, index) => {
        const { geometry } = comment;
        const edit = () => compose(geometry, index);
        const mark = document.createElement("span");
        mark.className = `mark drafted ${geometry.shape}`;
        place(mark, geometry);
        const tag = button(`+${index + 1}`);
        tag.className = "tag";
        tag.setAttribute("aria-label", `Edit comment ${index + 1}`);
        tag.addEventListener("click", edit);
        mark.append(tag);
        area.append(mark);
        const item = document.createElement("li");
        item.textContent = `${comment.text}, at ${where(geometry)} `;
        const change = button("edit");
        change.addEventListener("click", edit);
        const remove = button("remove");
        remove.addEventListener("click", () => {
          comments().splice(index, 1);
          save();
          close();
          draw();
        });
        item.append(change, " ", remove);
        list.append(item);
      });
    };

    // A drag: the pointer held by the image from its press, so a release
    // anywhere ends it, its box drawn as it moves.
    let drag = null;
    const moved = (event) => Math.hypot(event.clientX - drag.x, event.clientY - drag.y) >= still;
    const abandon = () => {
      drag?.live.remove();
      drag = null;
    };
    area.addEventListener("pointerdown", (event) => {
      if (event.target !== picture || event.button !== 0) return;
      event.preventDefault();
      area.setPointerCapture(event.pointerId);
      const live = document.createElement("span");
      live.className = "mark live region";
      drag = { id: event.pointerId, from: pixel(event), x: event.clientX, y: event.clientY, live, far: false };
    });
    area.addEventListener("pointermove", (event) => {
      if (drag?.id !== event.pointerId) return;
      drag.far ||= moved(event);
      if (!drag.far) return;
      place(drag.live, region(drag.from, pixel(event)));
      if (!drag.live.isConnected) area.append(drag.live);
    });
    area.addEventListener("pointerup", (event) => {
      if (drag?.id !== event.pointerId) return;
      const { from, live } = drag;
      const geometry = drag.far || moved(event) ? region(from, pixel(event)) : { shape: "point", x: from[0], y: from[1] };
      drag = null;
      live.className = `mark live ${geometry.shape}`;
      live.textContent = geometry.shape === "point" ? "+" : "";
      place(live, geometry);
      area.append(live);
      compose(geometry, null, live);
    });
    area.addEventListener("pointercancel", abandon);
    document.addEventListener("keydown", (event) => {
      if (event.key !== "Escape") return;
      if (drag) {
        area.releasePointerCapture(drag.id);
        abandon();
      } else close();
    });
    draw();
  }

  // Submitted as `lightbox submit`'s Request.
  const said = section.querySelector("output.said");
  section.querySelector("button.submit").addEventListener("click", async () => {
    const images = Object.values(draft.images).filter((one) => one.verdict || one.comments.length);
    const review = { batch: draft.batch, summary: draft.summary, images };
    said.textContent = "Submitting…";
    await post("/api/submit", { command: "submit", review }, said, "not submitted", () => {
      try {
        localStorage.removeItem(key);
      } catch {}
      location.reload();
    });
  });
}

// An undelivered review delivered again, as `lightbox deliver`'s Request.
for (const button of document.querySelectorAll("button.deliver")) {
  const said = button.nextElementSibling;
  button.addEventListener("click", async () => {
    said.textContent = "Delivering…";
    const request = { command: "deliver", review: Number(button.dataset.review) };
    await post("/api/deliver", request, said, "not delivered", () => location.reload());
  });
}
