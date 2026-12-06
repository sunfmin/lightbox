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

  // The comparison page: comments on this version, a click a point and a
  // drag a region, in the image's own pixels.
  const area = document.querySelector(".annotate");
  if (area) {
    const image = Number(section.dataset.image);
    const version = Number(section.dataset.version);
    const width = Number(section.dataset.width);
    const height = Number(section.dataset.height);
    const list = section.querySelector("ol.draft");
    const picture = area.querySelector("img");
    const pixel = (event) => {
      const box = picture.getBoundingClientRect();
      const x = Math.floor(((event.clientX - box.left) / box.width) * width);
      const y = Math.floor(((event.clientY - box.top) / box.height) * height);
      return [Math.min(Math.max(x, 0), width - 1), Math.min(Math.max(y, 0), height - 1)];
    };
    const percent = (part, whole) => `${(part * 100) / whole}%`;
    const draw = () => {
      for (const old of area.querySelectorAll(".mark.drafted")) old.remove();
      list.replaceChildren();
      judged(image, version).comments.forEach((comment, index) => {
        const { geometry } = comment;
        const mark = document.createElement("span");
        mark.className = `mark drafted ${geometry.shape}`;
        mark.textContent = `+${index + 1}`;
        mark.style.left = percent(geometry.x, width);
        mark.style.top = percent(geometry.y, height);
        if (geometry.shape === "region") {
          mark.style.width = percent(geometry.width, width);
          mark.style.height = percent(geometry.height, height);
        }
        area.append(mark);
        const item = document.createElement("li");
        const place =
          geometry.shape === "point"
            ? `(${geometry.x}, ${geometry.y})`
            : `(${geometry.x}, ${geometry.y}), ${geometry.width}×${geometry.height}`;
        item.textContent = `${comment.text}, at ${place} `;
        const remove = document.createElement("button");
        remove.type = "button";
        remove.textContent = "remove";
        remove.addEventListener("click", () => {
          judged(image, version).comments.splice(index, 1);
          save();
          draw();
        });
        item.append(remove);
        list.append(item);
      });
    };
    let start = null;
    area.addEventListener("pointerdown", (event) => {
      if (event.target !== picture) return;
      event.preventDefault();
      start = pixel(event);
    });
    area.addEventListener("pointerup", (event) => {
      if (!start) return;
      const [x0, y0] = start;
      const [x1, y1] = pixel(event);
      start = null;
      const across = Math.abs(x1 - x0) + 1;
      const down = Math.abs(y1 - y0) + 1;
      const geometry =
        across * down <= 16
          ? { shape: "point", x: x0, y: y0 }
          : { shape: "region", x: Math.min(x0, x1), y: Math.min(y0, y1), width: across, height: down };
      const text = prompt(geometry.shape === "point" ? "A comment on this point" : "A comment on this region");
      if (!text || !text.trim()) return;
      judged(image, version).comments.push({ geometry, text: text.trim() });
      save();
      draw();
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
