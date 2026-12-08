# 0006. A batch is measured against the version its own code descends from

Status: accepted, 2026-12-06; amended 2026-12-08 by ADR 0026 (the desk's baseline is the version last looked at) and ADR 0028 (but in one batch). Amends ADR 0001's "Versions" and "Baseline", and what ADR 0003's client sends.

## Decision

Each image of a batch is measured against one version, which the batch records beside its outcome:

- the version the latest batch saw at a commit that is an ancestor of, or equal to, this batch's commit;
- with no commit, or no such batch, the version the latest batch of the same worktree and branch saw;
- with none, the image's latest version, of any branch.

`changed` means the content differs from that version's, and makes a new version, numbered after the image's latest; `unchanged` means it is that version's. A sibling branch's or worktree's pictures never count.

Only `add` sees git (ADR 0003): the client sends its HEAD's ancestors, `git rev-list --max-count=500 HEAD`, and the store decides which batch counts. A client that sends none falls to the worktree and branch's latest.

That recorded version is the baseline while one batch is shown alone (ADR 0028): `add`'s `against` and that baseline are one column, `batch_images.against`.

Batches stored before keep their outcomes. Each was measured against the image's latest version then, so the migration records that: a changed version's predecessor, an unchanged one's own version.

## Why

Measured against the latest version of any worktree, two worktrees of one repo rendering at once flipped each image back to the other's content, a few bytes apart, in each batch. Counted on the owner's store, batch by batch, the changed images whose content equals an earlier version of the same image:

```sh
sqlite3 lightbox.db "select bi.batch, count(*), sum(exists(select 1 from versions v2 where v2.image=v.image and v2.sha256=v.sha256 and v2.seq<v.seq)) from batch_images bi join versions v on v.id=bi.version where bi.outcome='changed' group by bi.batch"
```

It printed 157 changed with 149 of them a return to an earlier version for batch 21; 25/24 for batch 16, 25/23 for 19 and 27/18 for 14. Most of a batch's changed images were another branch's pictures, not a change of its code.

The owner agreed to "compare against the version the batch's code descends from, not the global latest" on 2026-12-06, in the control-center session.

Recomputing the stored batches would need each one's ancestry, which was never recorded; the history was a day old.
