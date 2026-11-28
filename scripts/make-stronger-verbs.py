#!/usr/bin/env python3
"""Make writer/data/stronger-verbs.txt from Open English WordNet.

WordNet knows verbs that are "another verb, done in some manner" (its
troponyms): amble is "walk leisurely", trudge "walk heavily and firmly".
When a troponym's definition names an -ly adverb (or its adjective, or an
adverb meaning the same), the pair is a stronger verb:

    walk slowly = amble, shuffle, trudge…

Run it with the folder of the WordNet release in its WNDB form (data.verb,
index.sense…), from https://github.com/globalwordnet/english-wordnet:

    python3 scripts/make-stronger-verbs.py path/to/oewn2025 path/to/count_1w.txt > writer/data/stronger-verbs.txt

count_1w.txt is Peter Norvig's word counts from the Google Web corpus
(https://norvig.com/ngrams/, MIT): rare words (skreigh, cachinnate) are
left out, and the usual ones come first.

Open English WordNet is CC-BY 4.0; the file it makes says so at the top.
"""

import collections
import os
import re
import sys

# Adverbs that mean the same, beyond what WordNet's synsets say, as they
# come up in its definitions ("walk at a fast pace" for quickly).
ALSO = {
    "quickly": ["fast", "rapidly", "swiftly", "hurriedly", "hastily", "speedily", "quick", "rapid", "hurry", "haste", "hastily"],
    "fast": ["quickly", "rapidly", "swiftly", "hurriedly", "quick", "rapid"],
    "rapidly": ["quickly", "fast", "swiftly", "quick", "rapid"],
    "swiftly": ["quickly", "fast", "rapidly", "quick", "swift"],
    "slowly": ["slow", "leisurely", "sluggishly", "unhurriedly"],
    "quietly": ["softly", "low voice", "quiet", "soft", "under one's breath", "inaudibly", "silently"],
    "softly": ["quietly", "low voice", "quiet", "soft", "gently"],
    "loudly": ["loud", "noisily", "loud voice", "shrill", "noisy"],
    "angrily": ["anger", "angry", "irritably", "irritation", "annoyance", "fury", "furiously", "rage"],
    "happily": ["joy", "joyfully", "gleefully", "glee", "happy", "merrily", "delight"],
    "sadly": ["sorrow", "sorrowfully", "grief", "sad", "mournfully", "unhappily"],
    "carefully": ["caution", "cautiously", "careful", "care", "warily"],
    "heavily": ["heavy", "laboriously", "clumsily", "noisily"],
    "lightly": ["light", "gently", "delicately"],
    "gently": ["gentle", "softly", "lightly", "tenderly"],
    "nervously": ["nervous", "anxiously", "anxiety", "uneasily"],
    "awkwardly": ["awkward", "clumsily", "clumsy", "ungainly"],
    "clumsily": ["clumsy", "awkwardly", "awkward"],
    "aimlessly": ["aimless", "without purpose", "idly", "aimlessly", "without a destination"],
    "proudly": ["pride", "proud", "arrogantly", "haughtily", "pompously"],
    "suddenly": ["sudden", "abruptly", "abrupt", "unexpectedly"],
    "violently": ["violent", "forcefully", "force", "forcibly", "vigorously"],
    "forcefully": ["force", "forcibly", "violently", "vigorously", "hard"],
    "hard": ["forcefully", "force", "vigorously", "violently"],
    "tightly": ["tight", "firmly", "firm"],
    "firmly": ["firm", "tightly", "tight"],
    "briefly": ["brief", "quickly", "short"],
    "intently": ["intent", "intently", "steadily", "fixedly", "fixed"],
    "repeatedly": ["repeated", "repetitively", "again and again", "continually"],
    "noisily": ["noise", "noisy", "loudly", "loud"],
    "stealthily": ["stealth", "furtively", "furtive", "secretly", "sneakily", "quietly"],
    "furtively": ["stealth", "stealthily", "furtive", "secretly", "sneakily"],
    "greedily": ["greed", "greedy", "voraciously", "ravenously"],
    "eagerly": ["eager", "eagerness", "keenly", "avidly"],
    "lazily": ["lazy", "idly", "idle", "sluggishly"],
    "unsteadily": ["unsteady", "staggering", "shakily", "totter"],
    "playfully": ["playful", "play", "frolic", "sportively"],
    "excitedly": ["excited", "excitement", "agitation"],
    "rudely": ["rude", "impolitely", "disrespectfully", "insolently"],
    "sharply": ["sharp", "abruptly", "harshly", "curtly"],
    "harshly": ["harsh", "severely", "roughly"],
    "roughly": ["rough", "harshly", "violently"],
    "smoothly": ["smooth", "easily", "fluently", "gracefully"],
    "gracefully": ["grace", "graceful", "elegantly", "smoothly"],
    "confidently": ["confident", "confidence", "self-assured", "boldly"],
    "boldly": ["bold", "boldness", "daringly", "confidently"],
    "fiercely": ["fierce", "ferociously", "savagely", "violently"],
    "wildly": ["wild", "frantically", "uncontrollably"],
    "frantically": ["frantic", "wildly", "hurriedly", "desperately"],
    "steadily": ["steady", "constantly", "evenly"],
    "deeply": ["deep", "profoundly"],
    "completely": ["thoroughly", "entirely", "wholly", "totally", "utterly"],
    "thoroughly": ["completely", "thorough", "entirely", "carefully"],
    "badly": ["bad", "poorly", "carelessly"],
    "carelessly": ["careless", "heedlessly", "negligently", "badly"],
    "secretly": ["secret", "secretly", "covertly", "furtively", "stealthily"],
    "openly": ["open", "publicly", "frankly", "plainly"],
    "warmly": ["warm", "affectionately", "cordially", "kindly"],
    "coldly": ["cold", "coolly", "unemotionally"],
    "foolishly": ["foolish", "stupidly", "idiotically", "fool"],
    "tiredly": ["tired", "wearily", "weary", "fatigue"],
    "wearily": ["weary", "tired", "tiredly", "fatigue"],
}

# Everyday pairs WordNet's definitions don't make, first in the file.
EXTRA = {
    "say quietly": "murmur, whisper, mutter, breathe", "say softly": "murmur, whisper, breathe", "say loudly": "shout, call, yell, bellow",
    "say angrily": "snap, snarl, growl, bark", "say sharply": "snap, bark", "say quickly": "blurt, gabble", "say sadly": "sigh, lament",
    "say happily": "chirp, beam", "say nervously": "stammer, stutter", "say slowly": "drawl", "say firmly": "insist",
    "say coldly": "snap", "say suddenly": "blurt", "say excitedly": "gush, babble",
    "go quickly": "hurry, rush, dash, race, hasten", "go slowly": "dawdle, crawl, creep, amble", "go quietly": "creep, slip, steal, tiptoe",
    "move quickly": "dart, dash, hurry, rush, scurry", "move slowly": "crawl, creep, inch, edge", "move quietly": "creep, slip, steal, tiptoe",
    "move carefully": "edge, inch, pick", "move suddenly": "lurch, jerk, start", "move gracefully": "glide, flow",
    "walk quietly": "tiptoe, creep, pad, steal", "walk carefully": "tread, tiptoe, edge", "walk angrily": "stomp, storm, stamp",
    "walk aimlessly": "wander, drift, meander, roam", "walk confidently": "stride, strut",
    "run quickly": "dash, race, sprint, tear, bolt", "run slowly": "jog, lope, trot",
    "look quickly": "glance, glimpse", "look angrily": "glare, scowl, glower", "look closely": "peer, scrutinize, study, inspect",
    "look longingly": "gaze, yearn", "look carefully": "study, examine, scan",
    "close quietly": "ease", "close loudly": "slam, bang", "shut loudly": "slam, bang", "close firmly": "shut, slam",
    "eat slowly": "nibble, savour, pick", "drink slowly": "sip, savour", "drink quickly": "gulp, down, swig", "drink greedily": "gulp, guzzle, swill",
    "sit heavily": "slump, flop, collapse, sink", "sit quickly": "drop, plop", "sit lazily": "lounge, sprawl, loll",
    "smile slightly": "smirk", "smile widely": "beam, grin", "smile broadly": "beam, grin",
    "laugh loudly": "roar, guffaw, howl, cackle", "laugh quietly": "chuckle, titter, snicker",
    "cry loudly": "wail, sob, bawl, howl", "cry quietly": "weep, sniffle, whimper",
    "hold tightly": "clutch, grip, grasp, clasp, cling", "hold gently": "cradle, cup",
    "touch gently": "brush, caress, stroke, graze", "touch lightly": "brush, graze, skim, tap",
    "hit hard": "slam, smash, pound, wallop", "hit lightly": "tap, pat",
    "push hard": "shove, ram, thrust", "pull hard": "yank, wrench, heave, tug", "pull quickly": "yank, jerk, snatch",
    "take quickly": "grab, snatch, seize", "throw hard": "hurl, fling, pitch",
    "breathe heavily": "pant, gasp, wheeze", "breathe quickly": "pant, gasp",
    "think carefully": "ponder, weigh, deliberate, consider", "think deeply": "ponder, muse, brood",
    "open quickly": "fling, throw", "turn quickly": "spin, whirl, wheel, swivel",
    "fall heavily": "slump, crash, collapse, plummet", "climb quickly": "scramble, scurry, scale",
    "speak quietly": "murmur, whisper, mutter", "talk quietly": "murmur, whisper, mutter",
}

# Nouns that make an adjective a manner: "at a slow pace", "with heavy steps".
MANNER = {"pace", "voice", "manner", "way", "fashion", "step", "steps", "tone", "motion", "motions", "movement", "movements",
          "gait", "noise", "sound", "sounds", "stride", "strides", "breath", "breaths", "breathing", "speed", "rate", "force"}

# Adverbs in definitions that aren't how it's done ("hit especially hard").
NOT_MANNER = {
    "especially", "particularly", "usually", "typically", "generally", "chiefly", "mainly", "primarily", "normally", "frequently",
    "commonly", "formally", "informally", "literally", "figuratively", "slightly", "partly", "partially", "only", "actually", "really",
    "early", "mostly", "greatly", "originally", "certainly", "properly", "improperly", "specifically", "habitually", "relatively", "shortly",
    "regularly", "occasionally", "temporarily", "permanently", "finally", "initially", "eventually", "immediately",
    "directly", "indirectly", "simply", "merely", "nearly", "almost", "closely", "fully", "entirely", "completely", "thoroughly",
    "wholly", "totally", "utterly", "absolutely", "extremely", "highly", "largely", "readily", "successfully", "unsuccessfully",
    "naturally", "artificially", "legally", "illegally", "officially", "publicly", "privately", "physically", "mentally",
    "intentionally", "deliberately", "accidentally", "automatically", "socially", "sexually", "chemically", "electrically",
    "mechanically", "horizontally", "vertically", "laterally", "upwardly", "downwardly", "outwardly", "inwardly", "equally",
    "excessively", "moderately", "sufficiently", "insufficiently", "unnecessarily", "intermittently", "continuously", "constantly",
    "openly", "secretly", "wrongly", "rightly", "immodestly", "frugally",
}

# Verbs that are mostly something else (padded, a pig): last in a list.
DEMOTE = {"pad", "pig", "raven", "pop", "drive", "trend", "cut", "sheer", "slew", "pace", "curve", "twist", "stump", "clump",
          "kill", "down", "land", "boom", "blast", "nail", "fly", "hare", "troll", "gulp", "level", "cheek", "bay", "tone", "skin",
          "shin", "cock", "ruffle", "butterfly", "mash", "romance", "ground", "free", "clean", "strip", "spare", "abuse", "tend"}

# A word less common than this on the web is left out.
RARE = 40_000

# Verbs too vague to key on, or senses too far from everyday use.
SKIP_KEYS = {"be", "have", "do", "make", "get", "go", "change", "act", "move", "cause", "take"}


def read_lines(path):
    with open(path, encoding="utf-8") as f:
        for line in f:
            if line.startswith(" ") or not line.strip():
                continue  # the licence
            yield line.rstrip("\n")


def read_data(path):
    """synset offset -> (words, pointers [(symbol, offset, pos)], gloss)"""
    out = {}
    for line in read_lines(path):
        head, _, gloss = line.partition(" | ")
        f = head.split()
        offset, n = f[0], int(f[3], 16)
        words = [f[4 + 2 * i] for i in range(n)]
        at = 4 + 2 * n
        p = int(f[at])
        pointers = []
        for i in range(p):
            sym, off, pos = f[at + 1 + 4 * i: at + 4 + 4 * i]
            pointers.append((sym, off, pos))
        out[offset] = (words, pointers, gloss)
    return out


def clean(word):
    return re.sub(r"\(.*\)$", "", word).replace("_", " ").lower()


def definition(gloss):
    """The definition only: not its examples (in quotes, after a ;)."""
    d = gloss.split('"')[0]
    return d.strip().rstrip(";").strip()


def main(folder, counts):
    verbs = read_data(os.path.join(folder, "data.verb"))
    advs = read_data(os.path.join(folder, "data.adv"))
    adjs = read_data(os.path.join(folder, "data.adj"))

    # How common each word is, to put the usual ones first.
    freq = collections.Counter()
    with open(counts, encoding="utf-8") as f:
        for line in f:
            w, _, n = line.rstrip("\n").partition("\t")
            freq[w] = int(n)

    # Irregular forms, for the suggestions and for the words in the text.
    forms = collections.defaultdict(list)
    for line in read_lines(os.path.join(folder, "verb.exc")):
        f = line.split()
        if len(f) == 2 and " " not in f[1] and "_" not in f[1]:
            forms[f[1]].append(f[0])

    # The -ly adverbs, and the adjective each comes from (slowly, slow).
    adjectives = set()
    for line in read_lines(os.path.join(folder, "index.adj")):
        adjectives.add(line.split()[0])
    adverbs = set()
    for words, _, _ in advs.values():
        for w in words:
            w = clean(w)
            if w.endswith("ly") and len(w) > 4 and " " not in w and w not in NOT_MANNER:
                adverbs.add(w)
    adverbs.update(a for a in ALSO if a.endswith("ly"))
    base = {}
    for a in adverbs:
        for b in (a[:-3] + "y" if a.endswith("ily") else None, a[:-2], a[:-1] + "e" if a.endswith("bly") or a.endswith("tly") or a.endswith("ply") else None):
            if b and b in adjectives and len(b) > 2:
                base[b] = a
                break
    # Curated meanings: "with anger" for angrily.
    also = collections.defaultdict(set)
    for a, words in ALSO.items():
        for w in words:
            also[w].add(a)

    pairs = collections.defaultdict(set)
    for offset, (words, pointers, gloss) in verbs.items():
        d = definition(gloss).lower()
        if not d:
            continue
        tokens = re.findall(r"[a-z'-]+", d)
        mine = [clean(w) for w in words if " " not in clean(w) and "-" not in clean(w) and freq[clean(w)] >= RARE]
        if not mine:
            continue
        for sym, off, pos in pointers:
            if sym != "@" or pos != "v" or off not in verbs:
                continue
            parents = [clean(p) for p in verbs[off][0] if " " not in clean(p)]
            # The definition says what it's a manner of ("walk leisurely"),
            # so the adverb is about that verb.
            if not any(t == p or (t.startswith(p) and len(t) - len(p) <= 3) for p in parents for t in tokens):
                continue
            found = set()
            for i, t in enumerate(tokens):
                if t in parents:
                    continue
                if t in adverbs:
                    found.add(t)
                found |= also.get(t, set()) - NOT_MANNER
                after = tokens[i + 1:i + 3]
                if t in base and any(n in MANNER for n in after):
                    found.add(base[t])
            for phrase, advs_ in also.items():
                if " " in phrase and phrase in d:
                    found |= advs_ - NOT_MANNER
            for parent in parents:
                if parent in SKIP_KEYS or freq[parent] < RARE:
                    continue
                for a in found:
                    for m in mine:
                        if m != parent:
                            pairs[(parent, a)].add(m)


    # How common a verb is as a verb: its past form's count (padded, not
    # pad, which is mostly a noun).
    def past(w):
        irregular = [f for f in forms.get(w, []) if not f.endswith("ing") and not f.endswith("s")]
        if irregular:
            return irregular[0]
        if w.endswith("e"):
            return w + "d"
        if w.endswith("y") and len(w) > 1 and w[-2] not in "aeiou":
            return w[:-1] + "ied"
        return w + "ed"

    def as_verb(w):
        return max(freq[past(w)], freq[past(w)[:-2] + w[-1] + "ed"] if not w.endswith("e") else 0)

    used = set()
    out = []
    for (verb, adverb), options in sorted(pairs.items()):
        ranked = sorted(options, key=lambda w: (w in DEMOTE, -as_verb(w), w))[:8]
        out.append(f"{verb} {adverb} = {', '.join(ranked)}")
        used.add(verb)
        used.update(ranked)

    for key in EXTRA:
        verb, _ = key.split()
        used.add(verb)
        used.update(w.strip() for w in EXTRA[key].split(","))
    print("# Stronger verbs: a verb and an adverb, and verbs that do both.")
    print("# Made by scripts/make-stronger-verbs.py from Open English WordNet")
    print("# (https://en-word.net, CC-BY 4.0). Don't edit: your own go in")
    print("# stronger-verbs.txt in Writer's data folder.")
    for key, options in EXTRA.items():
        print(f"{key} = {options}")
    seen = set(EXTRA)
    for line in out:
        if line.split(" = ")[0] not in seen:
            print(line)
    print()
    print("# Irregular forms: a verb, and its other forms (past, -ing, -s).")
    for verb in sorted(used):
        if forms.get(verb):
            print(f"{verb} : {', '.join(sorted(set(forms[verb])))}")
    # Every common verb, to know the verb beside an adverb ("smiled" is
    # smile, not smil) and to check what's looked up online.
    common = set()
    for words, _, _ in verbs.values():
        for w in words:
            w = clean(w)
            if " " not in w and "-" not in w and "'" not in w and freq[w] >= RARE:
                common.add(w)
    print()
    print("# Verbs, a line of them at a time.")
    common = sorted(common | used)
    for i in range(0, len(common), 16):
        print("verbs: " + " ".join(common[i:i + 16]))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
