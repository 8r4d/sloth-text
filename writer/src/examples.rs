//! Worked examples for the builders: every step of every guide answered,
//! so a writer can see the kind of answer it wants ("Show an example").
//!
//! The plots and characters all come from one small sample story, so they
//! can be compared across structures:
//!
//! *The Ferryman's Daughter.* In the river town of Low Wick, Mara Vell,
//! seventeen, has rowed every inch of the shallows but never crossed the
//! Esk. Her father, Old Tam, runs the ferry and forbids it: her mother,
//! Elin, drowned crossing when Mara was six. Corran, the toll-keeper on
//! the Highmere bank, holds Tam's debt, due by the spring flood. One
//! morning the ferry is gone. Mara finds it sunk in the reeds, holed from
//! the inside: Tam sank it to keep her home. In its locker are Elin's ring
//! and a letter: Elin wasn't lost, she was leaving. With the flood rising,
//! Mara raises the boat and crosses alone to pay the debt with the ring.
//! Nell, who ran the ferry before Tam, teaches her the river; Wren Asher,
//! a barge hand in debt to Corran too, helps and complicates things.
//!
//! The essays all argue one thing: *In Praise of Slow Travel*.

use crate::guide::{Guide, Step};

/// What the examples come from, as the builder says it.
pub const SAMPLE_STORY: &str = "From The Ferryman's Daughter, a sample story: Mara, who has never crossed the river; her father, Old Tam; Corran, who holds his debt.";
pub const SAMPLE_ESSAY: &str = "From In Praise of Slow Travel, a sample essay.";

/// The example for the `at`th step of `guide`, as its builder walks it
/// (an essay's shared steps included), which is `step`.
pub fn example(guide: &Guide, at: usize, step: &Step) -> Option<&'static str> {
    // An essay's own steps come after the ones every essay starts with.
    let before = if is_essay(guide) { crate::essay::SHARED_BEFORE } else { 0 };
    let own = at.checked_sub(before).filter(|i| *i < guide.steps().len());
    match own {
        Some(i) => EXAMPLES.iter().find(|(name, _)| *name == guide.name).and_then(|(_, answers)| answers.get(i).copied()),
        None => SHARED.iter().find(|(name, _)| *name == step.name).map(|(_, answer)| *answer),
    }
}

/// Whether a guide's examples are from the sample essay.
pub fn is_essay(guide: &Guide) -> bool {
    crate::essay::GUIDES.iter().any(|g| g.name == guide.name)
}

/// The steps every essay shares, by name.
const SHARED: &[(&str, &str)] = &[
    ("In a Sentence", "Taking the slow way (trains, ferries, your own feet) gives you the trip back, not just the destination."),
    ("Title", "In Praise of Slow Travel\nThe Long Way Round\nWhy I Took the Ferry"),
    ("Length", "1,200"),
    ("Tags", "travel, trains, slow living"),
];

/// Each guide's examples, one for each of its steps, in order.
const EXAMPLES: &[(&str, &[&str])] = &[
    // ----- plots ---------------------------------------------------------------
    ("Story Spine", &[
        "In the river town of Low Wick lived Mara Vell, the ferryman's daughter, who had rowed every inch of the shallows but never once crossed the Esk.",
        "Every day she watched her father, Old Tam, take the ferry across to Highmere and back, and every evening he told her the river wasn't for her.",
        "Until one morning the ferry was gone from its mooring, and Corran the toll-keeper sent word: pay Tam's debt by the spring flood, or the crossing is his.",
        "Because of that, Mara took the old skiff out to search the river, and found the ferry sunk in the reeds, holed from the inside.",
        "Because of that, she learned her father had sunk it himself, and in its locker she found her mother's ring and a letter: Elin hadn't been lost on the river, she'd been leaving.",
        "Until finally, with the flood rising, Mara raised the boat, patched it, and crossed alone to pay Corran with the ring.",
        "Ever since then, Mara has taken the ferry across on Tam's off days, and Tam has learned to watch her go.",
    ]),
    ("Story Circle", &[
        "Mara Vell, seventeen, the ferryman's daughter in Low Wick, safe in the shallows of a river she's never crossed.",
        "She wants to cross the Esk, just once. What she needs is to stop living inside her father's fear.",
        "The ferry vanishes, Corran wants the debt by the flood, and Mara goes out on the river alone to find the boat.",
        "She searches the reeds and the far bank, dodges Corran's men, and finds the ferry sunk, holed from the inside.",
        "She finds what she was really looking for: her mother's letter. Elin wasn't lost crossing; she was leaving, and Tam has kept the river from Mara ever since.",
        "Raising the boat in the flood costs her the skiff and nearly her life, and the truth costs her the father she thought she knew.",
        "She crosses, pays Corran with her mother's ring, and rows home through the falling water.",
        "Back in Low Wick she's still the ferryman's daughter, but now she chooses the river, and Tam, for once, lets her.",
    ]),
    ("Kish\u{14d}tenketsu", &[
        "Low Wick at dawn: Mara mends nets on the landing while Old Tam readies the ferry, as every morning.",
        "Their day: the crossings, the regulars, the jar of coins for Corran's toll, the way Tam never lets Mara take the oars past the marker post.",
        "One afternoon the ferry carries a stranger: an old woman who asks for Elin Vell by name, and hums the song Mara's mother used to sing.",
        "Nothing is fought or won. Mara simply sees her father differently, and that evening Tam hands her the oars at the marker post.",
    ]),
    ("Freytag's Pyramid", &[
        "Low Wick, the Esk, the ferry. Mara, who has never crossed; Tam, who won't let her; a debt owed to Corran on the far bank, due by the spring flood.",
        "The ferry disappears. Mara hunts for it, Corran's men watch the banks, the river climbs, and the clues point closer to home.",
        "In the flooded reeds Mara finds the boat holed from the inside, and her father beside it: he sank it to keep her from crossing.",
        "Mara raises the boat anyway and crosses in the flood to pay Corran with her mother's ring, while Tam follows along the bank as far as he can.",
        "She rows home. The debt is paid, the ferry is theirs to share, and the marker post is just a post.",
    ]),
    ("MICE Quotient", &[
        "Milieu: Mara crossing the Esk\nInquiry: Who took the ferry?\nCharacter: Mara living inside Tam's fear",
        "Mara stands at the marker post she's never rowed past, looking across the water at Highmere.",
        "Dawn: the ferry's gone from its mooring. Who took it? And under that, the old question: why won't Tam let her cross?",
        "She accuses Corran and is laughed off the landing; she takes the skiff and the current spins her back; she finds the ferry, but holed, and can't raise it alone.",
        "The newest first: Tam admits he sank the ferry. Then the one inside it all along: Mara stops waiting for his permission.",
        "She raises the boat, crosses the Esk to Highmere, and steps onto the far bank.",
    ]),
    ("Three Acts", &[
        "Low Wick and its ferry. Mara wants to cross the Esk; Tam forbids it; Corran's debt hangs over them both.",
        "The ferry vanishes from its mooring the night before Corran's man comes to collect.",
        "Mara takes the old skiff out past the marker post for the first time, to search the river herself.",
        "She searches the reeds, questions the bargemen, meets Wren Asher, and is chased off the Highmere landing by Corran's men.",
        "She finds the ferry sunk in the reeds, holed from the inside: someone in Low Wick did this.",
        "The flood is coming early. Tam won't talk. Wren owes Corran too, and might sell her out.",
        "In the boat's locker, Mara finds her mother's ring and letter: Elin was leaving Tam. Tam sank the ferry so Mara wouldn't follow.",
        "Mara and Wren raise the boat in the rising water, and she crosses alone, through the flood, to lay the ring on Corran's table.",
        "The debt is paid. Tam meets her at the landing and, for the first time, hands her the ferry's rope.",
    ]),
    ("Seven Points", &[
        "Mara at the marker post, forbidden to row past it: the opposite of where she'll end.",
        "The ferry vanishes, and the debt is due by the flood: Mara has to go out on the river.",
        "Corran's men catch her on the Highmere landing and make it plain: the crossing will be theirs.",
        "She stops looking for someone to blame and starts acting: she finds the sunk ferry and decides to raise it herself.",
        "The flood comes early and takes the skiff; Tam, cornered, admits he sank the ferry.",
        "Her mother's ring, from the boat's locker, can pay the debt: Mara has everything she needs to cross.",
        "She crosses the Esk in the flood, pays Corran, and comes home a ferrywoman.",
    ]),
    ("Fichtean Curve", &[
        "Page one: the ferry's gone, and Corran's man is on the landing wanting the debt.",
        "Searching in the skiff, Mara is caught by the current past the marker post and nearly goes under, where her mother did.",
        "Corran's men catch her on the far landing and take the skiff.",
        "She finds the ferry holed from the inside, and Tam beside it.",
        "With the flood rising, she raises the boat and crosses alone to pay with her mother's ring.",
        "Home through the falling water; Tam on the landing; the oars handed over.",
    ]),
    ("Six Stages", &[
        "Mara in Low Wick, wanting what's across the river, held back by Tam's fear.",
        "The ferry vanishes: an opportunity disguised as a disaster. Someone has to go looking.",
        "Mara on the river in the old skiff, past the marker post, among currents, bargemen and Corran's men.",
        "Her goal hardens: find the ferry and pay the debt before the flood, or lose the crossing.",
        "Wren helps; she learns the channels; she finds the ferry in the reeds.",
        "She tells Tam she's going to raise it and cross, whatever he says. There's no going back to the shallows.",
        "The flood comes early, Corran raises the debt, and Wren's own debt puts him on the wrong side.",
        "Tam confesses he sank the ferry; the skiff is lost; Mara has no boat and no money.",
        "She finds her mother's ring and letter in the ferry's locker and, with Wren, raises the boat in the flood.",
        "She crosses alone and pays Corran at the Highmere landing.",
        "The crossing stays the Vells'; Mara and Tam run it together.",
    ]),
    ("The Hero's Journey", &[
        "Low Wick: nets, the ferry, Tam's rules, and the far bank she's only seen from the landing.",
        "The ferry vanishes, and Corran's man wants the debt by the spring flood.",
        "Mara waits for Tam to fix it, as he always has. He won't even talk about it.",
        "Old Nell, who ran the ferry before Tam, teaches her to read the river's colour and to go with the current instead of fighting it.",
        "She rows the skiff past the marker post.",
        "Bargemen who mock her, Wren who helps her (for a price), Corran's men on the far landing.",
        "Into the flooded reeds below the weir, where no one goes, following a slick of tar from the ferry's hull.",
        "She finds the ferry sunk, holed from the inside, and Tam beside it. Her father did this.",
        "In the ferry's locker: her mother's ring, and the letter that says Elin was leaving.",
        "The flood is rising and the debt is due at dawn: she has to raise the boat now.",
        "Crossing the Esk in full flood, alone, she nearly drowns where her mother did, and rows through.",
        "She pays the debt with the ring, brings the ferry home, and brings Tam the truth he's been hiding from.",
    ]),
    ("Save the Cat!", &[
        "Mara on the landing at dawn, watching the ferry leave without her.",
        "Nell, mending a net: \u{201c}The river only drowns the ones who fight it.\u{201d}",
        "Low Wick, the ferry, Tam's rules, Corran's debt, Mara's itch to cross, Wren on his barge.",
        "The ferry is gone from its mooring.",
        "Wait for Tam to sort it out, or go out on the river herself? Tam's silence decides it.",
        "She rows the old skiff past the marker post.",
        "Wren Asher, the barge hand who owes Corran too, and who teaches her the channels.",
        "Mara on the river: channels, currents, bargemen's gossip, a night on the Highmere landing.",
        "She finds the ferry sunk in the reeds, holed from the inside. A false victory: she's found it, but someone she knows did this.",
        "Corran raises the debt; the flood comes early; Wren is pressed to give her up; Tam won't speak.",
        "Tam admits he sank it. The skiff is gone. Her mother died on this river, and now she knows why.",
        "Mara alone in the wreck with her mother's letter: is she only leaving, the way Elin did?",
        "Nell's words, and the ring in the locker: she isn't running from anyone. She raises the boat.",
        "With Wren's help she raises the ferry, crosses the Esk in flood alone, and pays Corran with the ring.",
        "Mara at the ferry's oars at dawn, Tam on the landing watching her go, and come back.",
    ]),
    ("Romancing the Beat", &[
        "Mara Vell, the ferryman's daughter, who's never crossed the river and has decided she doesn't need anyone's help.",
        "Wren Asher, a barge hand from Highmere: charming, in debt to Corran, sure he'll never belong anywhere.",
        "Wren's barge nearly swamps Mara's skiff; she calls him something unrepeatable; he laughs and throws her a rope she won't take.",
        "He works on Corran's side of the river. She's leaving Low Wick the first chance she gets. Absolutely not.",
        "He knows the channels where the ferry might be; she knows the reeds. They need each other to find it before the flood.",
        "Night on the river: he hums the song her mother used to sing.",
        "He teaches her to read the current; she teaches him the river's old names, which no one in Highmere knows.",
        "They find the ferry together, and for a moment it feels like they're on the same side.",
        "A kiss in the flooded reeds; Wren says he'd stay in Low Wick if she asked.",
        "She sees him take coins from Corran's man.",
        "Corran knows where the ferry is. Only Wren could have told him.",
        "Mara shuts him out and goes to raise the boat alone.",
        "She tells him to go back to Highmere and stay there.",
        "Wren learns Corran will take the crossing at dawn; Mara learns Wren was paying off his own debt to keep Corran away from her.",
        "She sees she's been doing what her father did: keeping everyone at arm's length to stay safe.",
        "Wren brings his barge into the flood to help raise the ferry, losing his place with Corran for good.",
        "They cross together at dawn, and Mara rows.",
    ]),
    ("The Snowflake Method", &[
        "A ferryman's daughter crosses the river her father has forbidden her, to save the ferry he sank to keep her home.",
        "Mara Vell has never crossed the Esk. When the ferry vanishes and the toll-keeper Corran demands her father's debt by the spring flood, she goes looking for it. She finds it sunk in the reeds, holed from the inside, and learns her father sank it, and why: her mother didn't drown by accident, she was leaving. With the flood rising, Mara raises the boat and crosses alone to pay the debt, and comes home choosing the river for herself.",
        "Mara: wants to cross the Esk; needs to stop living inside her father's fear\nOld Tam: wants to keep Mara safe, and sank the ferry to do it\nCorran: wants the crossing, and the toll it brings",
        "Act one: Low Wick, the debt, the vanished ferry; Mara takes the skiff past the marker post. Act two: the search, Wren, Corran's men, the ferry found holed, Tam's confession, the skiff lost to the flood. Act three: the ring and the letter, raising the boat, the crossing in flood, the debt paid, home.",
        "Tam's story: a man whose wife crossed the river to leave him, who has spent eleven years making sure his daughter never would, and who learns that holding on is how you lose someone.",
        "1. Dawn: the ferry leaves without Mara.\n2. The empty mooring.\n3. Corran's man at the landing.\n4. Past the marker post.\n5. The Highmere landing.\n6. The ferry in the reeds.\n7. Tam's confession.\n8. The ring and the letter.\n9. Raising the boat.\n10. The crossing.\n11. Home.",
    ]),
    ("Ticking Clock Method", &[
        "The spring flood, three days away: Corran's debt is due when the river crests, or the crossing is his.",
        "No ferry, no money, and the only boat left is Mara's leaky skiff.",
        "The flood comes a day early, and Corran adds the lost ferry's tolls to what's owed.",
        "Pay with her mother's ring, the last thing of Elin's she has, or lose the crossing for good.",
        "She gives up the ring and keeps the crossing, and Tam, at last, tells her the truth about her mother.",
    ]),
    // ----- characters ------------------------------------------------------------
    ("Quick Sketch", &[
        "To cross the Esk, just once, and see Highmere for herself.",
        "To stop living inside her father's fear, and choose the river for herself.",
        "She waits for permission, then resents not getting it. It shows every time Tam says no.",
        "Short and dry, with a river word for everything: \u{201c}The current's sulking.\u{201d} She never says \u{201c}mother\u{201d}.",
        "Rope burns on both palms, and a habit of checking the water's colour before she answers a question.",
    ]),
    ("Positive Change Arc", &[
        "The river takes the ones who leave; staying in the shallows is staying safe.",
        "Her mother drowned crossing the Esk when Mara was six, and Tam has called it an accident ever since.",
        "To cross, just once, without being caught.",
        "To know that leaving and drowning aren't the same thing, and to choose for herself.",
        "At the marker post at dawn, oars shipped, watching the ferry go without her.",
        "Nell tells her Elin was the best pilot on the river. The best pilots don't drown by accident.",
        "With the letter in her pocket and the flood rising, she raises the boat and crosses anyway.",
        "She runs the ferry with Tam, crosses when she likes, and comes home because she wants to.",
    ]),
    ("Flat Arc", &[
        "Nell knows the river belongs to whoever learns it, not to whoever holds the landing.",
        "Corran's: the crossing belongs to whoever holds the debt.",
        "To see one more Vell learn the river properly before she's too old to watch.",
        "Corran offers her a cottage on the Highmere bank to stop teaching Mara. She keeps teaching.",
        "Mara, who learns to trust the current; and in the end Tam, who lets her go.",
    ]),
    ("Negative Arc", &[
        "Old Tam, from a father who protects his daughter to one who sinks his own living to keep her caged.",
        "If he holds on hard enough, no one else will leave.",
        "Elin crossed the Esk in a storm to leave him, and drowned.",
        "Mara safe on this bank, forever.",
        "The night he takes an axe to the ferry's hull.",
        "The ferry, his good name on the river, and very nearly his daughter.",
        "Too late to undo it, he stands on the landing and watches her cross: the one thing he swore he'd never allow.",
    ]),
    ("Antagonist", &[
        "Corran wants the Low Wick crossing, and the toll on every soul who uses it.",
        "Tam's ferry is falling apart and the debt is real. Under Corran the crossing would be safe and the landing mended.",
        "His family lost their own ferry to a flood and a creditor when he was a boy; he swore he'd be the creditor next time.",
        "Like Mara, he's spent his life wanting what's on the other bank.",
        "He'll take the crossing by law, but he won't let anyone drown for it. When Mara's skiff goes over, he's the one who pulls her out.",
        "His pride: he'll take a ring worth less than the debt rather than be seen to refuse Elin Vell's.",
    ]),
    // ----- essays (In Praise of Slow Travel) ---------------------------------------
    ("Argument", &[
        "The fastest way from London to Edinburgh is a seventy-minute flight. I took the eight-hour train, and it was the best part of the trip.",
        "Travelling slowly, by train, ferry or on foot, makes for better trips than flying, not worse ones.",
        "The journey becomes part of the trip: you watch the country change instead of skipping it.",
        "It's calmer: no security queue, no baggage limits, and room to read, walk about and look out.",
        "It's far lighter on the planet: a train journey makes a fraction of a flight's carbon.",
        "Most people don't have the time. A week's holiday can't spare two days of travel.",
        "Then go less far. A trip two hours away by train is still a trip, and you'll spend more of your week there, not in airports.",
        "Next time you plan a trip, price the slow way first. You may find you've gained a day, not lost one.",
    ]),
    ("They Say / I Say", &[
        "Travel is about the destination: get there fast and make the most of your time.",
        "The getting there is half the point, and the fastest way is often the worst.",
        "The slow way gives you the landscape, the people, and a mind that's arrived when your body does.",
        "Not everyone has days to spare, and trains can cost more than flights.",
        "True, so travel nearer, book early, and count the hours you'd lose to airports.",
        "If we only ever rush to places, we stop really going anywhere.",
    ]),
    ("Explainer", &[
        "Slow travel means choosing ways of getting somewhere that let you notice the journey: trains, ferries, bicycles, walking.",
        "It's calmer, it's lighter on the planet, and it turns travel time into part of the holiday.",
        "You plan around routes, not airports: a rail pass, a ferry timetable, a couple of overnight stops instead of one long hop.",
        "Toronto to Vancouver by train takes four days, through prairie and the Rockies, with a bed, a dining car and a glass dome to watch from.",
        "That it means travelling less. It usually means travelling nearer, and staying longer.",
    ]),
    ("How-To", &[
        "By the end you'll have planned a trip where the journey's as good as the place.",
        "A rail map, a ferry timetable, a flexible week, and a bag you can carry.",
        "1. Pick somewhere within a day by rail.\n2. Find a route with one good stop on the way.\n3. Book the trains early.\n4. Leave a day loose.",
        "Strikes and missed connections: keep a day spare, and buy tickets that let you take a later train.",
        "You arrive rested, with a stop you'd never have seen, and a story about getting there.",
    ]),
    ("Problem and Solution", &[
        "Holidays that leave us more tired than when we left.",
        "Anyone who has spent the first day of a week away getting over the journey there.",
        "Cheaper, faster flights just move the stress around: earlier alarms, longer queues, tighter connections.",
        "Make the journey part of the holiday: go by train or ferry, and go less far.",
        "The trip starts when you leave home, not when you land, and you come back rested.",
        "Plan your next trip from the rail map, not the flight search.",
    ]),
    ("Personal Essay", &[
        "Stuck on a stopped train outside Crewe for three hours, with nothing to do but look out of the window.",
        "That I was wasting my holiday, and that next time I'd fly.",
        "A field of hares, boxing in the evening light. Then a stranger shared her flask of tea, and her life story.",
        "Those three hours are the part of the trip I remember best.",
        "The time we try hardest to skip is often when we're most awake.",
    ]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_of_every_guide_has_an_example() {
        let all = crate::plot::GUIDES.iter().chain(crate::cast::GUIDES).chain(crate::essay::GUIDES);
        for guide in all {
            let table = EXAMPLES.iter().find(|(n, _)| *n == guide.name).unwrap_or_else(|| panic!("no examples for {}", guide.name));
            assert_eq!(table.1.len(), guide.steps().len(), "{}: one example for each step", guide.name);
        }
        for guide in crate::essay::GUIDES {
            for (i, (_, step)) in crate::essay::steps(guide).into_iter().enumerate() {
                assert!(example(guide, i, step).is_some(), "{}: no example for {}", guide.name, step.name);
            }
        }
        assert!(EXAMPLES.iter().all(|(n, _)| crate::plot::GUIDES.iter().chain(crate::cast::GUIDES).chain(crate::essay::GUIDES).any(|g| g.name == *n)), "an example for a guide that's gone");
    }

    #[test]
    fn examples_in_a_listed_form_read_as_the_builder_would() {
        let mice = crate::plot::GUIDES.iter().find(|g| g.name == "MICE Quotient").unwrap();
        let threads = example(mice, 0, mice.steps()[0].1).unwrap();
        assert_eq!(crate::plot::thread_lines(threads).len(), 3);
        let snowflake = crate::plot::GUIDES.iter().find(|g| g.name == "The Snowflake Method").unwrap();
        let characters = example(snowflake, 2, snowflake.steps()[2].1).unwrap();
        assert_eq!(crate::plot::character_lines(characters).len(), 3);
    }
}
