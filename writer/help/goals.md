# Goals, Statistics and Sprints

## Goals

Project Settings → Goals: words a day, a total for the Manuscript, a date to finish by, and a target new documents start with. With a date, the day's goal is worked out from what's left.

Any document can have its own target in the inspector; a folder's documents can be given one at once from its right-click menu.

## The goal ring

**Today**, in the status bar, fills as you write toward the day's goal. Reaching it is celebrated once a day. Click it for **Statistics**: the day's and week's words, streaks, a calendar of the year's writing, and rewards along the way.

## This document's target

When the open document has a target of its own (or a folder, its documents' added up), a smaller ring sits beside its word count in the status bar: **1,260 to go**. Give the document a [deadline](deadlines) too and it shows what today needs to finish on time instead: **85 / 252 today**, worked out from its words when you first opened it that day. Hover it for the date and what's left; click it to show the inspector.

## Writing time

Writer also counts the time you spend writing: all the time a project is open with Writer in front, typing or not, since planning, thinking and rereading are writing too. It stops only when nothing's been touched (no key, click, scroll or pointer movement) for fifteen minutes, and starts again when you're back. Time in another app doesn't count. On [Slow Pages](slow-pages)' quiet page and in [Moss](moss), it's the time spent typing, with pauses of up to five minutes counted in. Statistics shows today's, under the words.

## Log Today

Keep track of your writing somewhere else, such as a habit tracker or a log of your creative work? **Log Today** sends the open project's day to it in one click: its minutes, its words, and the project's name and kind (Novel, Essay, Journal… as Project Settings has it).

Set it up once, in **App Settings → Writing Log**: the address your tracker gives you, and its key. The key is kept in the Keychain (Credential Manager on Windows).

Then send the day from **Project → Log Today**, the **Log Today** button in Statistics, or a right-click on the goal ring in the status bar. Each project sends its own day. Send again later and the same day is brought up to date, so log as often as you like. What the tracker said comes up in the status bar.

> For a tracker of your own: Writer sends `POST` with `Authorization: Bearer` and the key, and JSON: `id` (the project's and the day's: letters, digits and dashes), `day` (YYYY-MM-DD), `minutes`, `words`, `project`, `kind` and `app`. Answer 2xx with a `message` to show, or anything else with an `error`.

## Sprints

Click **Sprint** in the status bar and pick a time for a burst of writing. The words written in it are counted, and Statistics keeps the week's sprints.

> With a project synced whole, each computer's words are added up, so the ring and the streaks count everything you wrote, anywhere.
