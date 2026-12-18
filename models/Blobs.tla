---------------------------- MODULE Blobs ----------------------------
(* lightbox_service's `add` / `persist` (crates/lightbox-service/src/lib.rs):
   adds running at once, each of the same picture, so of one blob. `persist`
   sequences writing each new blob whole under a name of its own and renaming
   it over (`stored`; one that finds the name there skips its write, and a
   concurrent rename error when the file already exists treats the existing blob as named),
   inserting the uncommitted rows, flushing the blobs' directory (`named`:
   Unix-only `sync_all` on `blobs/` and its parent; Windows flushes no
   directory, so the power-failure durability guarantee modeled by `Flush`
   applies on Unix), and finally `add` commits the rows that point at it. The
   power can fail between any two steps: a name not yet flushed is lost, as is
   each add not committed; a committed row stays. A picture `add` finds
   unchanged (its bytes the same, or no pixel of them visibly different)
   writes no blob: its row points at the kept version's, flushed before the
   add that made it committed, and reading it to compare is no step here.

   no-row-without-its-blob: a row never points at a missing blob. *)
EXTENDS Naturals

CONSTANT Adds

VARIABLES pc,      \* each add's step: "start", "written", "named", "flushed", "committed"
          named,   \* the blob's name is in the directory (lost on power failure unless flushed)
          durable, \* the blob's name outlasts a power failure
          row      \* a committed row points at the blob

vars == <<pc, named, durable, row>>

Init == /\ pc = [a \in Adds |-> "start"]
        /\ named = FALSE
        /\ durable = FALSE
        /\ row = FALSE

\* Written whole beside it and flushed, under its own name; or found there.
Write(a) == /\ pc[a] = "start"
            /\ pc' = [pc EXCEPT ![a] = IF named THEN "named" ELSE "written"]
            /\ UNCHANGED <<named, durable, row>>

\* Moved over the blob's name.
Rename(a) == /\ pc[a] = "written"
             /\ named' = TRUE
             /\ pc' = [pc EXCEPT ![a] = "named"]
             /\ UNCHANGED <<durable, row>>

\* The directory flushed: every name in it now outlasts a power failure.
Flush(a) == /\ pc[a] = "named"
            /\ durable' = named
            /\ pc' = [pc EXCEPT ![a] = "flushed"]
            /\ UNCHANGED <<named, row>>

\* The transaction holding its rows commits.
Commit(a) == /\ pc[a] = "flushed"
             /\ row' = TRUE
             /\ pc' = [pc EXCEPT ![a] = "committed"]
             /\ UNCHANGED <<named, durable>>

\* The fault: the power fails. Names not flushed are lost; each add not
\* committed is run again from its start.
PowerFails == /\ named' = durable
              /\ pc' = [a \in Adds |-> IF pc[a] = "committed" THEN "committed" ELSE "start"]
              /\ UNCHANGED <<durable, row>>

Next == \/ \E a \in Adds : Write(a) \/ Rename(a) \/ Flush(a) \/ Commit(a)
        \/ PowerFails

Spec == Init /\ [][Next]_vars

TypeOK == /\ pc \in [Adds -> {"start", "written", "named", "flushed", "committed"}]
          /\ named \in BOOLEAN /\ durable \in BOOLEAN /\ row \in BOOLEAN

NoRowWithoutItsBlob == row => (durable /\ named)
=============================================================================
