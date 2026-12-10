---------------------------- MODULE Delivery ----------------------------
(* One review's delivery (ADR 0033, crates/lightbox-service/src/delivery.rs). *)
(* One delivery to a store runs at a time, under delivery.lock, so a run    *)
(* is one process: it reads the review, looks for where an earlier run may *)
(* have put it (the comment on the issue `asked`, the issue filed on the   *)
(* checkout `filing`), asks the issue under way (`asked` stored, then the  *)
(* comment), else files one (`filing` stored, then the add), and keeps     *)
(* where it went. A kill can end a run between any two steps: what it      *)
(* stored stays, what it held in memory is lost, and the lock is let go.   *)
EXTENDS Naturals

CONSTANT MaxKills  \* how many runs are killed, at most

VARIABLES
    pc,        \* the run: "idle" (none), "look", "join", "asked", "file", "intended", "keep"
    delivery,  \* the store: "pending", "undelivered", "delivered"
    asked,     \* the store: it holds the issue under way the comment was asked of
    filing,    \* the store: it holds the checkout the review is being filed on
    la, lf,    \* the run's own asked and filing, as it will keep them
    result,    \* what the run found: "none", "joined", "filed", "undelivered"
    comments,  \* the tracker: comments of this review on the issue under way
    filed,     \* the tracker: issues filed for this review
    earlier,   \* the tracker lists an issue an earlier review of the project went to
    open,      \* that issue still takes work (factorium's answer to the comment)
    kills

vars == <<pc, delivery, asked, filing, la, lf, result, comments, filed, earlier, open, kills>>

Init ==
    /\ pc = "idle" /\ delivery = "pending"
    /\ asked = FALSE /\ filing = FALSE /\ la = FALSE /\ lf = FALSE
    /\ result = "none" /\ comments = 0 /\ filed = 0
    /\ earlier \in BOOLEAN /\ open \in BOOLEAN /\ kills = 0

\* deliver: takes the turn and reads the review; one delivered is left as it is.
Read ==
    /\ pc = "idle" /\ delivery # "delivered"
    /\ pc' = "look" /\ la' = asked /\ lf' = filing /\ result' = "none"
    /\ UNCHANGED <<delivery, asked, filing, comments, filed, earlier, open, kills>>

\* placed: `holds` reads the issue asked for the comment, then `issue list
\* --closed` the checkout filing on for the issue titled for this review.
Look ==
    /\ pc = "look"
    /\ IF la /\ comments > 0
       THEN /\ result' = "joined" /\ pc' = "keep" /\ UNCHANGED <<la, lf>>
       ELSE IF lf /\ filed > 0
       THEN /\ result' = "filed" /\ pc' = "keep" /\ la' = FALSE /\ UNCHANGED lf
       ELSE /\ pc' = "join" /\ la' = FALSE /\ lf' = FALSE /\ UNCHANGED result
    /\ UNCHANGED <<delivery, asked, filing, comments, filed, earlier, open, kills>>

\* placed: the issue asked is kept, as where the review was, before the comment.
Ask ==
    /\ pc = "join" /\ earlier
    /\ asked' = TRUE /\ la' = TRUE /\ filing' = lf /\ pc' = "asked"
    /\ UNCHANGED <<delivery, lf, result, comments, filed, earlier, open, kills>>

\* placed: `issue comment --unless-landing`: recorded, refused as the issue
\* takes no work (the next is tried, here none: it is filed), or failed.
Comment ==
    /\ pc = "asked"
    /\ \/ /\ open /\ comments' = comments + 1 /\ result' = "joined" /\ pc' = "keep"
          /\ UNCHANGED la
       \/ /\ ~open /\ la' = FALSE /\ pc' = "file" /\ UNCHANGED <<comments, result>>
       \/ /\ result' = "undelivered" /\ pc' = "keep" /\ UNCHANGED <<comments, la>>
    /\ UNCHANGED <<delivery, asked, filing, lf, filed, earlier, open, kills>>

\* factorium: the issue under way lands or closes, at any time.
Land ==
    /\ open /\ open' = FALSE
    /\ UNCHANGED <<pc, delivery, asked, filing, la, lf, result, comments, filed, earlier, kills>>

\* placed: the checkout filing on is kept, as where the review was, before the add.
Intend ==
    /\ \/ pc = "file"
       \/ pc = "join" /\ ~earlier
    /\ filing' = TRUE /\ lf' = TRUE /\ asked' = la /\ pc' = "intended"
    /\ UNCHANGED <<delivery, la, result, comments, filed, earlier, open, kills>>

\* filed: `issue add`, which files it, or fails filing nothing.
Add ==
    /\ pc = "intended"
    /\ \/ filed' = filed + 1 /\ result' = "filed"
       \/ result' = "undelivered" /\ UNCHANGED filed
    /\ pc' = "keep"
    /\ UNCHANGED <<delivery, asked, filing, la, lf, comments, earlier, open, kills>>

\* keep: where it went, asked, and filing while it is not delivered, in one write.
Keep ==
    /\ pc = "keep"
    /\ delivery' = IF result \in {"joined", "filed"} THEN "delivered" ELSE "undelivered"
    /\ asked' = la
    /\ filing' = (lf /\ delivery' # "delivered")
    /\ pc' = "idle"
    /\ UNCHANGED <<la, lf, result, comments, filed, earlier, open, kills>>

\* A fault: the run is killed between two steps.
Kill ==
    /\ pc # "idle" /\ kills < MaxKills
    /\ pc' = "idle" /\ kills' = kills + 1
    /\ UNCHANGED <<delivery, asked, filing, la, lf, result, comments, filed, earlier, open>>

Next == Read \/ Look \/ Ask \/ Comment \/ Land \/ Intend \/ Add \/ Keep \/ Kill

Spec == Init /\ [][Next]_vars

TypeOK ==
    /\ pc \in {"idle", "look", "join", "asked", "file", "intended", "keep"}
    /\ delivery \in {"pending", "undelivered", "delivered"}
    /\ {asked, filing, la, lf, earlier, open} \subseteq BOOLEAN
    /\ result \in {"none", "joined", "filed", "undelivered"}
    /\ comments \in Nat /\ filed \in Nat

\* The promise: a review has one home, a comment on the issue under way or
\* the one issue filed for it, never two; and one delivered has it.
AReviewJoinsTheIssueUnderWay ==
    /\ comments + filed <= 1
    /\ delivery = "delivered" => comments + filed = 1
=============================================================================
