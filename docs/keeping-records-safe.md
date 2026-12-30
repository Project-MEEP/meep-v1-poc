# Keeping your Meep records safe

**Meep 1.0 isn’t finished yet, and you can’t use it for your records today.**
This page describes how it will work when it is. Windows and Mac aren’t ready.
<!-- crates/meep-web/src/main.rs starts nothing yet; docs/decisions/VZ-03.md; quickstart.md. Remove this note at the release. -->

## Before you start

<!-- Spec 002 FR-022, FR-052, US6 scenario 5 and T140. FOUND-02 item 2 as amended by FOUND-11. -->
Meep 1.0 assumes you’re the only person using the computer.
**Anyone using your computer account can see everything in Meep.**
Programs running under your account can reach Meep too. When you open
Meep, a one-time check keeps other computer accounts from connecting.
Meep cannot protect you from someone with administrator access.

<!-- Spec 002 FR-024, T120 and research.md (network drives and file locks). Synced folders: docs/known-issues.md, XDL8 (mended in #141 and #175; issue #205 closed). -->
Keep the folder where Meep saves your records on your computer’s own drive.
Don’t put it on a shared network drive. The lock that keeps two copies of
Meep from changing the same file at once may fail there. Don’t put it in a
folder that another program syncs or restores either: old files that come
back can damage your records.

When Meep 1.0 is finished, it will warn you when its folder is inside OneDrive, Dropbox or iCloud
Drive, and on a Mac inside the system's cloud folder. Today Meep does not show that warning yet,
so check this yourself. **Even then, it cannot see every case, and no warning does not mean the
folder is safe.** It will not see Google Drive on Windows, an iCloud Drive moved to another
place, a second work account, or SharePoint libraries. It will not see a folder you added to a
service by hand, services other than those named, backup programs, or a service you set up
while Meep is open (until the next start). On Linux it will see Dropbox only. Keep Meep's folder
out of anything that copies files to another place.

## When you first open Meep

<!-- Spec 002 FR-002 to FR-004 and FR-017. FOUND-02 item 3. -->
**Print your recovery key or keep it somewhere safe offline.** Meep shows
it once. In version 1.0 you can’t replace it after setup.

Normally, Meep opens your records automatically. If it loses its key,
for example after you reinstall the operating system, use your recovery
key. If you lose both keys, nobody can unlock those records. If you made a
backup earlier, it can still give you back what it contains.

## When you make a backup

<!-- Spec 002 FR-023. FOUND-02 item 1. -->
**Anyone with the backup file can read everything in it.** Meep 1.0
leaves that file unencrypted. Keep it somewhere only you can access.

## What someone looking at the files can tell

<!-- Spec 002 FR-001, FR-046. -->
Meep encrypts the file it uses for your records and the history of changes.
Without a key, someone with a copy can’t read the contents or count the
records. They can see the file’s size, dates and times. The size gives a rough
idea of how much you’ve saved because Meep 1.0 adds no extra space to
hide it.

They can also see whether there are backups, files Meep uses to save
changes (the write-ahead log and journal), files for troubleshooting
and files used to start Meep. The startup log shows error codes and
when they happened.

## When you delete a record

<!-- Spec 002 FR-010, US3 scenario 5 and T120. -->
**Earlier backups and exports still contain the record until you delete
those copies yourself.** Meep can’t take them back. It also can’t erase
temporary copies your computer keeps or old data left behind as your
drive spreads wear across its storage.

<!-- Spec 002 FR-010, FR-011 and FR-041. -->
For details on when Meep finishes clearing its own files and what stays
in the history, see [Deleting a record](deletion.md).
