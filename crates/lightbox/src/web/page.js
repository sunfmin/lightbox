// Each time in the reader's own zone.
for (const time of document.querySelectorAll("time[data-epoch]")) {
  time.textContent = new Date(Number(time.dataset.epoch) * 1000).toLocaleString();
}

// The comparison's overlay: this version faded, each pixel that differs
// from the baseline's in red.
const load = (src) =>
  new Promise((done, failed) => {
    const image = new Image();
    image.onload = () => done(image);
    image.onerror = failed;
    image.src = src;
  });

for (const canvas of document.querySelectorAll("canvas[data-new]")) {
  Promise.all([load(canvas.dataset.base), load(canvas.dataset.new)]).then(([base, now]) => {
    const width = Math.max(base.naturalWidth, now.naturalWidth);
    const height = Math.max(base.naturalHeight, now.naturalHeight);
    const pixels = (image) => {
      const scratch = document.createElement("canvas");
      scratch.width = width;
      scratch.height = height;
      const context = scratch.getContext("2d");
      context.drawImage(image, 0, 0);
      return context.getImageData(0, 0, width, height).data;
    };
    const [a, b] = [pixels(base), pixels(now)];
    canvas.width = width;
    canvas.height = height;
    const context = canvas.getContext("2d");
    const out = context.createImageData(width, height);
    let differ = 0;
    for (let i = 0; i < a.length; i += 4) {
      const same = a[i] === b[i] && a[i + 1] === b[i + 1] && a[i + 2] === b[i + 2] && a[i + 3] === b[i + 3];
      if (same) {
        const grey = 255 - (255 - (b[i] + b[i + 1] + b[i + 2]) / 3) * 0.3;
        out.data.set([grey, grey, grey, 255], i);
      } else {
        differ += 1;
        out.data.set([239, 68, 68, 255], i);
      }
    }
    context.putImageData(out, 0, 0);
    const said = document.querySelector("output[for=diff]");
    if (said) said.textContent = `${differ} of ${width * height} pixels differ.`;
  });
}
