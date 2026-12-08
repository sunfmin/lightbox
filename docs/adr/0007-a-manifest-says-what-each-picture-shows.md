# 0007. A manifest beside the images says what each picture shows

Status: accepted, 2026-12-06; amended 2026-12-08 by ADR 0028 (no batch page: the desk lays the pictures out by flow and screen). Amends ADR 0001's "UI" grouping and what ADR 0003's client sends.

## Decision

A renderer says, for each picture, its screen, the state of that screen, and its variant (named dimensions with values, such as `language=ar`, `appearance=dark`), in a manifest, a file named lightbox.json, it writes from its own test declarations, never by hand.

- One manifest per directory, not one per image: a run of hundreds of pictures writes one file. It names each image by its path from its own directory, so one manifest at a render's output root covers a directory per language below it. `add` reads the manifest in each image's directory and in each above it up to the repo's root; an image two manifests name is refused (`bad_manifest`), never chosen between.
- `add` reads it on the client, with the images (ADR 0003), and sends each image's screen, state and variant with it; `batch_images` records them, all three null for an image no manifest names. They are recorded per batch, as the renderer said then, not on the image.
- The batch page groups those pictures by screen, then state: one representative per state, the variant the project's images were rendered in most, the first of those tied; the others in a matrix that opens on a click. A state is new or unchanged only when each of its pictures is, else changed, and the batch list counts states so beside pictures. Pictures no manifest names stay grouped by directory, and a batch without any answers the view it answered before.
- It may give a picture its scale, the pixels it was rendered at to a point (an iPhone's 3); 1 when left out. Unlike the rest it is recorded on the version, a fact of its bytes, and every page hands it to the browser as the picture's density, so a picture is drawn at the size it has on its screen: the owner asked for a 2x render shown at 1x, never one pixel to a point. Read from the image file instead, it would be lost: a browser's screenshot carries no density.
- `lightbox add --help` is the manifest's only description.

## Why

Images are known only by repo and path (ADR 0001), so the page grouped them by directory, and the renderers encode screen, state and variant in file names. One rollmind run was 373 pictures, about 18 screens by name prefix, the rest variants: a person saw hundreds of tiles and could not tell which were one screen state in several variants. Parsing file names would bind lightbox to each renderer's naming; the renderer already knows what it rendered, so it says it.
