How to work out a product's flows: what its users come to do, each as the screens they walk through, so that the person can follow the whole product on the desk.

You work them out from the product; lightbox only finds what it can compute is missing. Do the steps in order. The shapes of the two files you end with, the manifest (`lightbox.json`) and the flow file (`lightbox.flows.json`), are in `lightbox add --help`.

## 1. List what users come to do

Read the README, the glossary, and then the code that decides what can be reached: the routes or the navigation, the tabs and menus, the screens' own files, what opens the app from outside (a link, a share, a notification). Write down two lists:

- every **screen** a user can reach, by the code's own name for it. A sheet, a dialog or a tab with a task of its own is a screen;
- every **goal**: what someone opens the product for, in a user's words, such as "Book a table". A goal is not a screen ("Settings") and not a feature of the code ("Sync engine"). First use, signing in, paying and leaving (deleting the account, exporting) are goals too, where the product has them.

Done when every screen is needed by some goal. One that no goal needs points at a goal you missed: ask who opens it, and what for.

## 2. Write each goal as a flow, its main line only

A flow's steps are what the user sees when all goes well, from where they start to where they have what they came for, usually 3 to 10 of them. Each step is one screen in one state.

- What may happen beside the main line is no step: empty, loading, failed, refused, a confirmation most users never meet. Those stay states of their screen, drawn by tests, and the desk lists them under the step on that screen.
- A failure is a flow only when getting out of it is itself what the user does, such as "Recover a lost password".
- More than 10 steps are usually two goals; fewer than 3 are usually part of another one. Keep a short flow when it is whole.
- The same screen may be a step of several flows, and of one flow twice in two states.
- Order the flows by how much they matter to a user: what the product is for first.

Write the steps the product has, also those no test draws yet: that is how a missing picture is found.

## 3. Tell a screen from a state from a variant

- A **screen** is a place in the product: `booking`.
- A **state** is what that place shows, because of what the user did or what the data is: `empty`, `filled`, `refused`.
- A **variant** is the same screen in the same state, rendered another way: a language, an appearance (light, dark), a size, an orientation, a device, a text size, a theme. It goes into `variants`, never into the name of a state, and is never a screen of its own.

The test: would the sentence "the user is at … and sees …" change? Booking in German and in dark is still `booking`, `filled`. So a test that draws one state in eight languages writes eight pictures of one state: not states `de`, `en`, `fr`, and not a screen `languages`, `matrix` or `ipad`.

Use the names the manifests already have. Where the product's tests write none, or put a variant in a name, change the test that writes the manifest, and write each renamed picture at a new path: a picture whose variants change at the same path is a `clash`. With no screenshot test yet, choose the names here and have the tests take them.

## 4. Place every screen

Go through the screens of step 1, and those the manifests name, one by one: each has a step in at least one flow. A screen a user reaches is never left out because it is small, rare or dull: a paywall, the privacy page, the profile and the settings each belong to the goal that leads there, or have a flow of their own ("Change what the app may send").

Only what no user comes to may be excused, in `lightbox.excuses.json` at the repo's root, beside the flow file and written by hand:

```json
{
  "kind": "lightbox.excuses",
  "version": 1,
  "no_flow": [
    { "screen": "not-found", "reason": "the error page of an address that does not exist; no goal leads there" }
  ],
  "no_variant": [
    { "screen": "lamp", "state": "light", "reason": "the lamp is switched on: what it shows, not the appearance" }
  ]
}
```

- `no_flow` excuses a whole screen from the flows. Right: an error page, the pictures a test harness draws of itself, a part drawn alone to test it. Never right: a screen a user reaches, or "no time yet".
- `no_variant` excuses a name that only looks like a variant: of a state, or of a screen with `state` left out. Right: the word says what the screen shows. Never right: the picture is the same state rendered another way.
- Each says why in `reason`. One without a reason, or of a screen or state no picture shows any more, is a gap itself.

## 5. Write the labels in the person's language

Labels are each flow's and step's `name` and `description`. Write them all in one language: the first under `chosen` in what `lightbox languages` answers. When it is empty, keep the language the flow file declares, which another host of the repo may have chosen, and write a file that declares none in English. Say which in the flow file's `language`, such as `"language": "zh-Hans"`; a chosen `zh` is met by `zh-Hans` or `zh-Hant`. `screen` and `state` stay the code's own names, untranslated.

A name says what the user does ("Pick a time"), a description what they then see, in the product's own words.

## 6. Check the gaps

Commit, run the screenshot tests, then `lightbox add <the directory they write>` (`--dry-run` first, to write nothing). `gaps` in its answer is what is missing of the project once that batch lands; `lightbox next --all` answers the same as tasks, of what has landed. Each kind, and what to do:

- `unnamed-pictures`: no manifest names them. Have the test that draws them write one.
- `variant-in-name`: a screen or a state holds a word for a language, an appearance, a size or a text size, and the project's pictures differ by it. Step 3; else excuse it. A name is read in words, parted at whatever is no letter or digit and where a capital follows a small letter (`iPhone` stays one). A language is a tag or its English name (`de`, `zh-hans`, `german`); an appearance `dark` or `light`; a size `narrow`, `wide`, `landscape`, `portrait`, `iphone`, `ipad`, `tablet`, `desktop`, points such as `375x667`, the width of a `size` the state is rendered in, or `small`, `smallest`, `large`, `larger`, `largest`, `biggest` before `phone` or `screen`; a text size `ax3`, `a11y3`, `xxl`, `xxxl`, or those words before `text`, `type` or `font`. The pictures differ by it when their `variants` hold two values or more of its kind (for a language, when it is one of theirs), when two names differ by such words alone, or when the name without the word is a name too. A tag that is an English word as well (`he`, `hi`, `id`, `it`, `ms`, `no`, `uk`, as in `no-results`) never counts by itself.
- `no-flow-file`: there are pictures and no flow file. Steps 1 to 5.
- `screen-in-no-flow`: step 4.
- `step-without-picture`: no picture shows the step's screen state. Write a screenshot test that draws it; when a picture shows it under another name, use that name. Remove the step only when the product has no such step, never because it has no picture.
- `label-language`: step 5. The flow file declares no `language`, or one that is not the person's first. The labels are written again when that first language changes; with none chosen, whatever language the file declares is no gap.
- `bad-excuse`: give the reason, or remove the excuse.

A picture the tests no longer draw counts for none of them (`lightbox deleted --help`). Done when no gap is left but a `step-without-picture` whose test you cannot write now: leave the step, and it stays reported.

Where `trot-cli` writes the flow file (the repo has `qa/flows/`), change the flows there, never the file.

To have the gaps filed as work every night, a repo factorium runs adds `lightbox next --all` to its `[idle]` tasks line (`lightbox next --help`).

## An example, whole

A small app books tables at restaurants. Its router has `/`, `/r/:id`, `/r/:id/book`, `/bookings`, `/bookings/:id`, `/account` and a page for any other address; its tests draw it in English and German, light and dark.

Goals: book a table; change or cancel a booking; be reminded, or not. Not goals: "Restaurants" (a screen), "German" (a variant), "No table free" (a state beside the main line).

The manifest its screenshot test writes beside the pictures, five of them shown:

```json
{
  "kind": "lightbox.manifest",
  "version": 1,
  "images": {
    "en-light/search-results.png": { "screen": "search", "state": "results", "variants": { "language": "en", "appearance": "light" }, "scale": 2 },
    "de-dark/search-results.png": { "screen": "search", "state": "results", "variants": { "language": "de", "appearance": "dark" }, "scale": 2 },
    "en-light/search-empty.png": { "screen": "search", "state": "empty", "variants": { "language": "en", "appearance": "light" }, "scale": 2 },
    "en-light/book-chosen.png": { "screen": "book", "state": "time-chosen", "variants": { "language": "en", "appearance": "light" }, "scale": 2 },
    "en-light/not-found.png": { "screen": "not-found", "state": "default", "variants": { "language": "en", "appearance": "light" }, "scale": 2 }
  }
}
```

The flow file:

```json
{
  "kind": "lightbox.flows",
  "version": 1,
  "language": "en",
  "flows": [
    {
      "name": "Book a table",
      "description": "A guest finds a restaurant and has a table for tonight",
      "steps": [
        { "name": "Search", "description": "Restaurants nearby with a table free", "screen": "search", "state": "results" },
        { "name": "Open a restaurant", "description": "Its menu, its place and the times left", "screen": "restaurant", "state": "open" },
        { "name": "Pick a time", "description": "The time and the number of guests, ready to confirm", "screen": "book", "state": "time-chosen" },
        { "name": "Have the table", "description": "The booking, with its number", "screen": "booking", "state": "confirmed" }
      ]
    },
    {
      "name": "Cancel a booking",
      "description": "A guest who cannot come gives the table back",
      "steps": [
        { "name": "Find the booking", "description": "Every booking to come, the next first", "screen": "bookings", "state": "upcoming" },
        { "name": "Open it", "description": "The booking and what can be done with it", "screen": "booking", "state": "confirmed" },
        { "name": "See it cancelled", "description": "The table is given back", "screen": "booking", "state": "cancelled" }
      ]
    },
    {
      "name": "Choose the reminders",
      "description": "A guest says when the app may write to them",
      "steps": [
        { "name": "Open the account", "description": "Who they are, and what the app may send", "screen": "account", "state": "signed-in" },
        { "name": "Turn reminders off", "description": "The switch is off and saved", "screen": "account", "state": "reminders-off" }
      ]
    }
  ]
}
```

`search`/`empty` is drawn and is no step: the desk lists it under "Search". `not-found` is in no flow and excused, as above. If no test draws `booking`/`cancelled`, `add` answers `{"kind": "step-without-picture", "of": {"booking": ["cancelled"]}, …}`: the test is written, the step stays.
