# 0033. A review joins the review issue under way

Status: accepted, 2026-12-09. Replaces ADR 0001's "each review becomes ONE factorium issue".

## Decision

- A review that asks something goes to its project's checkout as a comment on the review issue under way there; only when none can take it is it filed as a new issue, which later reviews join.
- Only an issue an earlier review of the same project went to is joined, found in the store, never by title; one no worker has started too. Of several, the newest.
- Whether an issue still takes work is factorium's answer to the comment itself (`factorium issue comment --unless-landing`): refused as landing, closed or waiting for a person, the next is tried.
- The comment only points, as an issue's body does, and widens the issue's acceptance to this review.
- One delivery to a store runs at a time, so reviews sent at once end in one issue.
- A review has one home. The issue asked is stored before the comment is made, and the checkout filed on before the issue is filed; any failure but those refusals leaves the review undelivered, and the next delivery first looks for the comment on that issue, then for the issue titled for the review on that checkout, closed ones too.
- The receipt says joined or filed. The submit step stays (ADR 0014), and nothing files a review apart.

## Why

The owner, 2026-12-09: 「如果当前有 work 正在工作的话，我们是不是应该只是当做当前 work 的一个评论评论上去，而不是每次都新建一个 issue？」, and 「是，都同意」 to the rules above. That day five reviews sent in 15 minutes became five issues, several with workers at once, and one worker found its defect already fixed by another.

The newest, over the oldest: its worker likely has the most left to do, so the review waits least on a hand-in. Undo: the order in `joinable`.

Asking by the comment, over reading the issue's status first: between a read and a comment the worker may hand in, and the comment would reach nobody.

Undo: deliver each review by filing it; those joined stay where they are.
