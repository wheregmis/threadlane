# Decision delivery and staged migration

On local main f8ac52f0, desktop and CLI answers use the same immediate
transaction. The run revision, request, live and stop predicates guard the
insert. Clearing the request consumes that revision. The decision ID orders
pending rows. Resolve task and project through the run in this account's
store. Never use marker contents to pick a worker or grant authority.

1. Keep schema 39. After commit, signal the local hub. A single marker can
   cover many answers. Removal only acknowledges the hint. The existing
   delivery pass handles pending rows in order, including after restart or
   writes from older clients. Failed answer writes remain pending. Retry
   uses the existing pass interval with no attempt limit. A crash after
   writing but before acknowledgment relies on the existing answer file
   still being present. Verify worker consumption across that boundary
   before claiming exactly-once effects.
2. Before expanding, compare disposable hub runs with and without hints.
   Record commit-to-worker receipt percentiles, full passes and CPU over
   equal idle and busy windows. Exercise a disconnected worker, reused
   question paths, two spaces, and termination before send and before ack.
   The current loop still runs a full pass on a hint. Idle sleep stays
   at 500 ms. Live waits add up to five existence checks per 250 ms.
3. Reconcile T281 findings and T283 task states before emitting result
   events. Integrate schema 40 role memory and 41 permission receipts first.
   Allocate the next free migration for transitions lacking durable rows.
   Key by space, project, task, run, revision and consumer. Commit with the
   state change, revalidate dependencies and capacity before dispatch,
   and back off failed consumers independently with a capped delay.
4. Trace review, repair and re-review through follow_up and
   retry_waiting_fixes. Keep verdict authority with the independent reviewer.
   Route facts through Lead before owner escalation. Check #1303/#1310 and
   #1305/#1312 before changing Inbox routing. Reconcile publication and CI
   with #1295/#1299 and #1270/#1304, and routine results with #1262/#1267.
   Keep watch, take_turns and ordered dispatch as the fallback for results,
   reconnect and released capacity until each consumer passes replay tests.
