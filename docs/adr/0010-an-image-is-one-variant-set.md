# 0010. An image is one variant set

Status: accepted, 2026-12-06; amended 2026-12-08 by ADR 0028 (no batch page: clashes are on the desk). Amends ADR 0001's "Identity of an image" and "Versions", and ADR 0007's batch page.

## Decision

An image, its project and its path, is one variant set: the pictures at one path are rendered in one set of a manifest's variants (ADR 0007). A picture whose variant set differs from the one the version it is measured against (ADR 0006) was rendered in is two pictures sharing a path, not a change.

- The set a version was rendered in is what the latest batch that saw it recorded, before the batch being measured.
- `add` answers such a picture with the outcome `clash`, not `changed`, and a field `clash` naming both sets; it is not refused. Its content differs, so it makes a version as `changed` does, and the next batch is measured against it: a path two renderers write is a clash at every add, until each set has a path of its own. Only a picture a manifest named, then and now, can be one; the same content is unchanged, whatever its manifest says.
- The batch page shows the clashes first, apart from the changed pictures and never folded, each with both sets; the batch list counts them as `clash`.
- `lightbox doctor` names each image whose variant sets, over its latest batches, move from one set to another at least twice. One move is a renderer's change of its own. A deleted image (ADR 0016) is left out: no batch draws it again to clear it.
- The store's changed pictures whose sets differ from their `against`'s, by the same rule, became `clash` when it was migrated.

## Why

rollmind's Mac and iPhone screen tests wrote one path for one screen state, so each run flipped the image back to the other device's picture: batches 49 and 52 of the owner's store counted 373 changed pictures each, all a return to earlier content, and the owner read it as "sometimes many, sometimes few". The manifest already said so: `App/out/zh-Hans/activities-edit-hide.png` was recorded with `"device":"mac"` in batch 49 and `"device":"iphone"` in batch 52.

A field over a refusal: a refused `add` would lose the batch's other pictures, and a gate that tolerates the refusal would lose the signal; the outcome keeps both, and `doctor` keeps the signal past the batch.
