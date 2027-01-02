# Foundation owner-facing messages (FR-035, FR-042, PLAN-26, R10).
# Exact wording comes from specs/002-foundation/contracts/owner-messages.md; change both together.

store-already-open = Meep may already be open. If it isn't, restart your computer and try again.
store-created-recovery-key = Your recovery key is shown below. It is shown only once. Print it or write it down and keep it somewhere safe. If you lose both this key and the one on your computer, your data cannot be recovered.
# First run, owner confirmed 2026-12-29 (#175)
first-run-restarted = The first start was not finished, so Meep made a new recovery key. If you wrote down an earlier key, throw it away. It does not open anything.
first-run-confirm = Type your recovery key to show you have saved it. Meep finishes setting up only when it matches.
# The setup page: Confirmed (owner, 2027-01-01)
first-run-title = Set up Meep
first-run-show-key = Show my recovery key
first-run-finish = Finish setup
first-run-key-shown-before = Meep has already shown this recovery key. If you saved it, type it below. If not, close Meep and open it again to get a new key.
recovery-key-print = Print it on paper. Anyone who can open a PDF or screenshot of it can read your key.
recovery-key-field = Recovery key
# The recovery page: Confirmed (owner, 2027-01-01)
recovery-open-data = Open my data
recovery-key-lost = I don't have my recovery key
# The start page and the end of Meep: Confirmed (owner, 2027-01-01)
meep-open = Meep is open.
close-meep = Close Meep
meep-closed = Meep is closed. You can close this tab.
store-needs-recovery-key = Meep cannot find the key it keeps on this computer. Enter your recovery key to open your data.
# Confirmed (D167 C2 b)
store-keychain-unreachable = Meep cannot reach this computer's keychain right now, so it cannot open your data automatically. Your data is safe. Restart your computer and try again, or enter your recovery key.
store-lost-both-keys = Your data cannot be opened without a key, and there is no way around this. If you have an owner backup, you can restore it into a new store.
store-wrong-key = That key does not open this store. Check it and try again.
store-damaged-readonly = Some of your data could not be read. Meep has opened what it can, and you cannot make changes. You can make a rescue backup of what can be read.
store-damaged-readonly-interim = Some of your data could not be read. Meep has opened what it can, and you cannot make changes.
# Confirmed (T103; owner, 2026-12-29)
work-copy-folder-refused = Meep could not make sure the temporary folder is private. Check the folder permissions, then try again.
# Confirmed (T103; owner, 2026-12-29)
work-copy-no-space = There is not enough space to make a temporary copy of your data. Free up space where your data is kept, then try again.
# Confirmed (T103; owner, 2026-12-29)
work-copy-failed = Meep could not make a temporary copy to check your data. Close other programs that may be using your data, then try again.
# Confirmed (T103; owner, 2026-12-29)
work-copy-remove-failed = Meep could not remove the temporary copy it just made. Close other programs that may be using it, then start Meep again.
# Confirmed (T103; owner, 2026-12-29)
store-original-changed = Meep could not confirm that your original files stayed the same. Close other programs that may be using them, then start Meep again.
# Confirmed (#262, owner, 2026-12-29)
wal-copy-kept = Some of your newest changes may be missing, because the file that held them could not be read to the end. Meep opened everything it could read and kept a copy of your data as it was: { $folder }. Keep this folder.
# Confirmed (#262, owner, 2026-12-29)
wal-copy-failed = Some of your newest changes may be missing, because the file that held them could not be read to the end. Meep could not keep a safe copy first, so it did not open your data. Nothing was changed. Check that your disk has free space, then start Meep again.
# Confirmed (#175, owner, 2026-12-29). Only the reserved folder name.
store-missing-with-copy = Your data file is missing, but an earlier copy is still here: { $folder }. Meep did not open, change or delete anything. Keep this folder.
# Confirmed (T103, FR-045, 2026-12-29)
work-copy-cleanup-failed = Meep could not remove a temporary copy left by an earlier start. The copy is here: { $folder }. Close other programs that may be using it, then start Meep again.
# Confirmed (#273, FR-045, owner, 2026-12-31). Only the reserved folder name.
work-copy-kept = Meep found a working copy from an earlier check that may hold newer records than your data file. Meep kept it in the folder { $folder }. Nothing was changed.
store-unreadable = Meep cannot read your data file. It has not been changed. Restore your latest owner backup into a new store.
# Confirmed (LIST-01, owner, 2026-12-31)
store-folder-unreadable = Meep could not look into the folder where your data is kept, so it did not start. Meep itself changed nothing. Check that the folder is there and that your account may open it, then start Meep again.
store-first-run-unproven = Meep found an unfinished first start beside your data, so it did not open or delete anything. Your data is unchanged.
store-version-too-new = This store was made by a newer version of Meep. Update Meep to open it. Nothing was changed.
history-does-not-verify = Your history does not verify. The first entry that does not match is number { $seq }. The most likely causes are a software fault or the store being edited outside Meep.
# Approved wording (T155)
history-from-newer-version = Some history was written by a newer version of Meep. It is kept unchanged. Update Meep to see it.
# Confirmed (#173; owner, 2026-12-29, word for word)
records-missing-readonly = Records missing from your data file: { $count }. Your history shows no deletion for them. The most likely causes are a software fault or the store being edited outside Meep. You can view the rest, but you cannot make changes. Keep all your earlier backups: the missing records may be in them.
backup-not-encrypted-warning = This backup is not encrypted. Anyone who has the file can read everything in it. Keep it somewhere safe.
backup-made = Backup saved. It shows your data as of { $time }.
# Confirmed (T105, T142; owner, 2026-12-30, word for word); no screen shows these yet
rescue-backup-made = Rescue backup saved. Records in it: { $count }, as of { $time }. It does not include: { $unreadable }. Keep your earlier backups: they may hold what is not in this one.
rescue-backup-already-there = Meep made no new rescue backup, because this folder already has one with the same content: { $file }. It does not include: { $unreadable }.
backup-unconfirmed = Meep could not confirm the backup. A file may still be in the folder. Your data is unchanged. Try again.
backup-changes-after = Changes you made after { $time } aren't in this backup.
backup-make-another = Make another backup
backup-failed = The backup did not finish, so no backup file was made. Your data is unchanged. Try again.
# Confirmed (#177; owner, 2026-12-29, word for word)
backup-too-large = Your data is larger than a Meep backup can hold, so no backup file was made. Your data is unchanged. Trying again will not help. Keep your earlier backups, and report this code: { $code }
# Confirmed (T105; owner, 2026-12-31, word for word)
backup-too-large-old-history = Your data and its old, unverified history are together larger than a Meep backup can hold, so no backup file was made. Your data is unchanged. Trying again will not help. Keep your earlier backups, and report this code: { $code }
# Confirmed (#177; owner, 2026-12-29, word for word)
backup-nearly-too-large = Your backup was saved, but it has reached { $percent } percent of the most a Meep backup can hold. Past that, Meep cannot make new backups. Check for a newer version of Meep.
# Confirmed (T105; owner, 2026-12-31, word for word)
backup-old-history-unknown = Meep can no longer tell where part of your old, unverified history came from, so this backup marks that part as from an unknown import. Your current records are in the backup and are not affected.
# Confirmed (T105; owner, 2026-12-31, word for word)
backup-old-history-missing = Part of the old, unverified history that Meep kept is missing, so it is not in this backup. Your current records are in the backup and are not affected.
backup-records-unreadable = { $count } of your records could not be read, so no backup file was made. Your data is unchanged. You can make a rescue backup of what can be read.
backup-records-unreadable-interim = { $count } of your records could not be read, so no backup file was made. Your data is unchanged.
last-successful-backup = Last successful backup: { $time }
last-successful-backup-none = You have not made a backup yet.
restore-needs-replace-everything = This store already holds data. Restoring will replace everything in it. Choose "Replace everything" to continue.
restore-goes-back = This backup is { $count } changes older than your current data. Restoring it loses those changes.
restore-same-history = This backup holds the same history as your current data.
restore-cannot-compare = This backup is from a different history than your current data, so Meep cannot say how much would change.
restore-other-account = This backup belongs to a different Meep account than your current data. To replace your current data with it, type "Replace everything" again. Meep keeps your current data as a safety copy.
restore-refused = This backup cannot be restored, and nothing was changed. These problems were found: { $problems }
restore-version-too-new = This backup was made by a newer version of Meep and cannot be read by this one. Nothing was changed. Update Meep and try again.
restore-backup-damaged = This backup file is damaged or incomplete, so it cannot be restored. Nothing was changed. Try another backup.
restore-backup-unreadable = Meep could not finish reading the backup file, so it did not restore it. Nothing was changed. Check that the drive holding the backup is still connected, then try again. If another program opened and saved the backup file again, restore the original backup file Meep wrote instead.
restore-rescue-warning = This is a rescue backup from a damaged store. It does not include: { $unreadable }. The old history is kept only as an unverified archive.
restore-unknown-parts = This backup comes from a newer version of Meep. It holds parts that this version does not know, and they will not be restored. To keep them, update Meep first.
# Confirmed (T105; owner, 2026-12-31, word for word)
restore-later-backups-too-large = After this restore, your data and its old, unverified history will together be larger than a Meep backup can hold. Meep will not be able to make new backups of it.
restore-new-recovery-key = This is the new recovery key for the data you are restoring. It is shown only once. Keep it somewhere safe. Nothing has been replaced yet: Meep finishes the restore only after you type this key. After that, your old recovery key does not open the restored data. Keep the old key too: it is the only key that opens the safety copy of your earlier data. You can discard it after you remove the safety copy.
restore-record-unreadable = A restore was interrupted, and Meep cannot read its notes, so it has stopped there. Your data is still saved. You can restore your latest backup.
restore-inconsistent = A restore was interrupted and its files do not match what Meep recorded, so Meep has stopped there. Restore your latest backup.
restore-old-stranded = Meep found your earlier data set aside in the folder { $folder } by an interrupted restore, and it is not back in place yet. Meep has not changed anything and will not start a new store over it.
restore-other-computer = A restore was started on another computer and must be finished there. Open Meep on that computer to finish it.
restore-plan-too-new = A restore was started by a newer version of Meep. Update Meep to finish it.
restore-leftover-folder = Meep found a folder named { $folder } left by an earlier restore, so it has not started a new store beside it. Nothing was changed. If the folder is empty, choose "Remove the empty leftover restore folder", then open Meep again.
restore-leftover-not-empty = The folder { $folder } is not empty, so Meep did not remove it. Nothing was changed.
restore-leftover-store-open = Meep could not remove the folder { $folder } while your data is open. Nothing was changed. Close Meep wherever it is open, then open it again and choose "Remove the empty leftover restore folder".
restore-leftover-remove-failed = Meep could not remove the folder { $folder }. Nothing was changed, and your data is as it was. Check that no other program has the folder open, then try again.
restore-leftovers = Meep found a folder named { $folder } left by an earlier restore, so it did not start this restore. Nothing was changed. If the folder is empty, close Meep, open it again and choose "Remove the empty leftover restore folder", then try the restore again.
restore-path-too-long = The folder where your data is kept has a path too long for this restore. Nothing was changed. Move your Meep data to a folder with a shorter path, then try again.
restore-no-computer-id = Meep could not read this computer's identity from its keychain, so it did not restore. Nothing was changed. Restart your computer and try again.
restore-store-busy = Meep could not get your data ready for the restore because it is still in use, so it did not restore. Nothing was changed. Close any other Meep window, wait a moment, then try again.
restore-store-changed = Your data changed after Meep showed you what this restore would replace, so it did not restore. Nothing was changed. Start the restore again to see what it would replace now.
restore-not-undone = Meep could not finish undoing the restore it started, so your data can't be opened right now. Your earlier data is still saved and unchanged. Close Meep and open it again: Meep finishes undoing the restore when it starts.
restore-no-hard-links = The place where your data is kept does not support a step this restore needs, so nothing was changed. Move your Meep data to a folder on this computer's own drive, then try again.
restore-backup-changed = The backup file changed or was moved after Meep checked it, so Meep did not restore it. Nothing was changed. Make sure the backup file is where you left it, then start the restore again.
restore-mismatch = Meep checked your restored data against the backup before using it, and they did not match, so it did not restore. Nothing was changed.
restore-no-space = There is not enough free space where your data is kept to restore this backup safely, so Meep did not restore it. Nothing was changed. Free up at least { $needed } of space, then try again.
restore-key-not-used = The restore was undone, so the new recovery key shown during it was not used. You can discard the key with ID { $key_id }. Your earlier recovery key still opens your data.
# 7c2b3: Confirmed (D199)
restore-replaced = Meep restored your backup. Your earlier data was kept, unchanged, as a safety copy in the folder { $folder }, and Meep never deletes it. Keep your old recovery key for as long as you keep that copy: you may need it to open the copy.
restore-replaced-unverified = Meep restored your backup. Meep could not check your earlier data, which may be damaged, so it kept it exactly as it was in the folder { $folder }, and never deletes it. Some of it may not open again. Keep your old recovery key for as long as you keep that folder.
restore-no-safety-copy = Meep could not keep an exact copy of your current data, so it did not restore. Nothing was changed. Check that the drive that holds your data is connected and working, then try again.
restore-cannot-tell = A restore was interrupted, and Meep needs a recovery key to go on, so it has stopped there. Your data is still saved. If you started the restore on another computer, open Meep there. Otherwise, find your recovery key, then open Meep again.
restore-ask-old-key = A restore was interrupted and must be undone, but Meep cannot get the key for your earlier data from this computer's keychain. That data is still saved. Type the recovery key you had before the restore to undo it.
restore-ask-new-key = A restore was interrupted after your backup was put in place, but Meep cannot get its key from this computer's keychain. Your data is still saved. Type the new recovery key the restore showed you to finish it.
restore-undone-at-start = A restore was interrupted, so Meep undid it when it started. Your data is as it was before the restore.
restore-finished-at-start = A restore was interrupted after your backup was put in place, so Meep finished it when it started. Your restored data is open, and your earlier data was kept as a safety copy in the folder { $folder }. Keep your old recovery key for as long as you keep that copy.
restore-finished-at-start-unverified = A restore was interrupted after your backup was put in place, so Meep finished it when it started. Your restored data is open. Meep could not check your earlier data, which may be damaged, so it kept it exactly as it was in the folder { $folder }, and never deletes it. Some of it may not open again. Keep your old recovery key for as long as you keep that folder.
restore-recovery-failed = A restore was interrupted, and Meep could not finish putting your data in order when it started, so it has not opened it. Your data is still saved in its folder. Close Meep and open it again. If this keeps happening, do not move or delete anything in that folder.
restore-finished-read-only = Meep restored your backup, but could not finish tidying up, so your data is open read-only for now. Close Meep and open it again. If this comes back, check that your disk has free space.
restore-safety-folder-exists = A safety copy from this exact moment already exists, which can happen when your computer's clock changes, so Meep did not start this restore. Nothing was changed. Wait a minute, then try again.
restore-live-unreadable = Some of your current data could not be read, so Meep cannot say how much this restore would change. Before it restores, Meep keeps your current data exactly as it is now.
recovery-key-confirm = Type your new recovery key to show you have saved it. Meep finishes the restore only when it matches.
recovery-key-mismatch-group = Group { $group } does not match the key shown. Check that group and type it again. Nothing was changed.
address-invalid-segments = That address must have exactly five parts separated by dots.
address-invalid-segment = Each part of the address must start with a letter and use only letters, numbers and hyphens.
save-failed = Your change could not be saved, and nothing was changed. Try again.
store-read-only = Your data is open in read-only mode, so changes cannot be saved.
request-refused = Meep could not accept this page's request. Close this page and open Meep again. If this keeps happening, clear your browser's cookies.
record-changed = This item was changed in another window after you opened it, so your change wasn't saved. Copy anything you typed that you want to keep, then reload to see the latest version and try again.
record-not-found = That item no longer exists. It may have been deleted.
record-unreadable = This item could not be read. The rest of your data is not affected. You can make a rescue backup of what can be read.
record-deleted = This item was deleted, and Meep can no longer open it. If you made a backup before it was deleted, it is still in that backup.
internal-error = Something went wrong inside Meep. If this keeps happening, report this code: { $code }
store-recovered-new-key = Your data is open. Meep has stored a new key on this computer, so next time it opens without your recovery key.
store-recovered-key-not-stored = Your data is open, but Meep could not store a new key on this computer. You will be asked for your recovery key next time.
recovery-key-group-mistyped = Group { $group } of your recovery key has a typing mistake. Check that group and try again.
recovery-key-id = Recovery key ID: { $key_id }
record-delete-backups-note = Backups you made and copies Meep kept before this deletion still contain this item until you delete them.
recovery-key-not-valid = That doesn't look like a recovery key. A recovery key is 13 groups of 7 digits. Check it and try again.
# The launch file: Confirmed (SEC-08)
launch-check-failed = This page could not confirm that it reached Meep, so it stopped and did not sign you in. Close this page and open Meep again. If this keeps happening, your browser may be sending pages through another computer (a proxy). Ask someone who looks after this computer.
launch-needs-javascript = Meep needs JavaScript to open. Turn it on in your browser, then open Meep again.
# A form with JavaScript off (spec 010 FR-040): Confirmed (owner, 2027-01-01)
form-needs-javascript = Turn on JavaScript to use this form.
# The page check failed (spec 010 FR-040): Confirmed (owner, 2027-01-01)
page-check-failed = This page could not reach Meep, so its form is off. Open Meep again.
# A start that fails or ends without a sign-in: Confirmed (owner, 2026-12-27)
start-no-address = Meep could not start because this computer did not give it a connection to your browser. Restart your computer, then open Meep again. If this keeps happening, report this code: { $code }
start-no-browser = Meep could not open your browser. Check that a web browser is installed and opens, then open Meep again. If this keeps happening, report this code: { $code }
start-folder-refused = Meep could not use its own folder on this computer, so it did not start. Ask someone who looks after this computer to check the folder { $folder }, and report this code: { $code }
start-no-sign-in = Meep did not hear from your browser within a minute, so it closed. Open Meep again. If this keeps happening, your browser may be sending pages through another computer (a proxy).
start-not-on-macs = Meep does not run on Macs yet.
# A start that waits for the last one to finish: Confirmed (owner, 2026-12-28)
start-waiting = Meep is waiting for the last start to finish. This can take up to a minute.
# The store folder is inside a sync service: Confirmed (owner, 2026-12-29; #182, D163, D167 B15)
store-in-sync-folder = Your Meep data is in a folder that a sync service copies to other computers. This can damage your data if Meep is open on two computers at once. Make a backup, then ask someone who looks after this computer to keep Meep's folder out of that service.
