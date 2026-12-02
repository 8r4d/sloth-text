# Backups and Restoring

Writer keeps backups of each project for you, and you can make your own.

## Automatic backups

When you close a project, and once a day while it's open, Writer saves a dated zip of the whole project if anything's changed. The newest few are kept (ten to begin with). App Settings → Backups: turn them on or off, choose how many to keep, or choose where they go. Each project's are in a folder of its own.

## Backing up by hand

**More → Back Up…** saves a dated zip of the whole project wherever you choose: another drive, or a cloud folder. These are never cleared out.

## Restoring

**More → Restore from Backup…** puts the project back as it was in a backup. Choose the zip (it starts in the project's automatic backups), check what it says, and **Restore**.

- The project as it is now is backed up first, as "… before restoring", so a restore can be undone by restoring that.
- Documents, the binder, their notes and the Canvas go back to the backup's. Snapshots and the writing log stay as they are: days written since still count, and snapshots taken since are kept.
- If the project syncs, the restored project goes to the [web helper](web-helper) as the newest, and your other computers take it at their next sync. Let the computer you restored on sync before writing on the others.

> Don't restore a synced project by unzipping a backup over its folder by hand: the backup holds the sync record from its day, so the restored documents look out of date and the helper's newer versions come straight back. Restore from Backup… sees to that.

## Another computer

To put a synced project on another computer, use **Get Project from the Helper…** on the start screen, not a copied folder. A copy has no sync record of its own; if one syncs anyway, the helper's versions win and the copy's own are kept as snapshots of each document, so an old copy can't go out over newer writing. See [One Project, Every Computer](syncing).
