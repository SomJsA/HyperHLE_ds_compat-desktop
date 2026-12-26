# Thread synchronization and stalled frame diagnostics

## Named semaphores

FMOD can try a new name when an exclusive create returns `SEM_FAILED` with `EEXIST`. A plain open shares the named object. Multiple open handles stay valid until their matching closes. Unlinking removes the name and allows a new object to use it while existing handles remain live. When a waiting thread resumes, the scheduler removes that thread from the wait set.

Run the `semaphore::` and `ds_stall::` tests in the library. For an audio regression, start a new process, load the same save, pause, resume, switch scenes and exit normally. Verify that both sound and rendering continue. `[DSsem]` reports exclusive creation collisions at powers of two. The message alone does not establish the cause of a freeze.

## Stalled frame snapshots

For the supported game, after the first frame, the main event loop checks whether the guest has presented a new frame. At roughly 1.5, 4 and 10 seconds of continuous foreground inactivity it logs `[DSstall]` once per threshold. Each snapshot covers at most 32 active guest threads, with up to 12 bounded return addresses per thread, the current PC and LR, and available wait and ownership information.

A new frame, leaving the foreground or a gap in polling longer than one second resets the timer. Frame stepping disables observation. Set `TOUCHHLE_DS_STALL_TRACE=0` before launching to turn it off. This diagnostic does not wake threads or change timing policy. A loading screen can legitimately keep the same frame. If the event loop itself stops, these snapshots may never be written.

Keep the session ID, build, graphics settings, recent presentation counters, timing of the audio interruption and the relevant log excerpt together. Remove personal data before sharing.
