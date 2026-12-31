//! The complete tutorial's words: four blocks of lessons, each with what one has to know and
//! what one does on the map to have learnt it. The window is [`crate::ui_lessons`].

use crate::editor::{LogicMode, Tool};
use crate::i18n::tr;
use crate::ui::Action;
use crate::ui_guide::{Go, State};

/// How it is known that a step was done.
pub enum Done {
    /// A change of one of these names is made while the lesson is open.
    Made(&'static [fn() -> &'static str]),
    /// The map has more of this than when the lesson was opened.
    More(fn(&State) -> usize, usize),
    Has(fn(&State) -> bool),
    Placed,
    Saved,
    Checked,
    Tried,
    Driven,
    /// Only who did it knows.
    Hand,
}

pub struct Step {
    pub text: &'static str,
    pub done: Done,
    pub show: Option<Go>,
}

/// The small drawing of a lesson.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Drawing {
    Street,
    Junction,
    Block,
    Stop,
    Line,
    Light,
}

pub struct Lesson {
    /// What it is kept under among those done.
    pub id: &'static str,
    pub title: &'static str,
    pub theory: Vec<&'static str>,
    pub drawing: Option<Drawing>,
    pub steps: Vec<Step>,
}

pub struct Block {
    pub title: &'static str,
    pub lessons: Vec<Lesson>,
}

fn step(text: &'static str, done: Done, show: Go) -> Step {
    Step { text, done, show: Some(show) }
}

fn hand(text: &'static str) -> Step {
    Step { text, done: Done::Hand, show: None }
}

pub fn all() -> Vec<Block> {
    let act = Go::Act;
    vec![
        Block { title: tr("1. Streets and junctions", "1. Streets and junctions"), lessons: vec![
            Lesson { id: "place", title: tr("The map and its real place", "The map and its real place"), drawing: None, theory: vec![
                tr("A map is made of squares of 300 metres, the tiles. You add them where you need them: a line of 10 km does not need the whole district, only what is seen from the bus.", "A map is made of squares of 300 metres, the tiles. You add them where you need them: a line of 10 km does not need the whole district, only what is seen from the bus."),
                tr("If you tell it where on the Earth your map is, everything else can be laid over the truth: the satellite picture, the streets' names, the bus lines, the stops and the buildings. Do it first: moving a map later is a lot of work.", "If you tell it where on the Earth your map is, everything else can be laid over the truth: the satellite picture, the streets' names, the bus lines, the stops and the buildings. Do it first: moving a map later is a lot of work."),
                tr("Save often. Ctrl+Z undoes any step, also the big ones that make a whole zone.", "Save often. Ctrl+Z undoes any step, also the big ones that make a whole zone."),
            ], steps: vec![
                step(tr("Open Map > Real place, look for your town and set the place of the map.", "Open Map > Real place, look for your town and set the place of the map."), Done::Placed, act(Action::Geo)),
                step(tr("There, load the satellite picture: it is what you will trace.", "There, load the satellite picture: it is what you will trace."), Done::Hand, act(Action::Geo)),
                step(tr("Save the map with Ctrl+S.", "Save the map with Ctrl+S."), Done::Saved, Go::Save),
            ] },
            Lesson { id: "street", title: tr("A street and its parts", "A street and its parts"), drawing: Some(Drawing::Street), theory: vec![
                tr("A street has its carriageway with the lanes, the kerb and the footway on each side. The lanes are what the AI drives on: their number and their direction matter more than their paint.", "A street has its carriageway with the lanes, the kerb and the footway on each side. The lanes are what the AI drives on: their number and their direction matter more than their paint."),
                tr("Choose the type before you draw: a town street of 7 to 9 metres, an avenue, a dirt road. You can change it later with a right click on the street.", "Choose the type before you draw: a town street of 7 to 9 metres, an avenue, a dirt road. You can change it later with a right click on the street."),
                tr("Draw from one end to the other with few clicks. A bus of 12 metres does not take a curve of less than some 12 metres of radius. Move streets marks in red the one that is too tight.", "Draw from one end to the other with few clicks. A bus of 12 metres does not take a curve of less than some 12 metres of radius. Move streets marks in red the one that is too tight."),
            ], steps: vec![
                step(tr("With the Roads tool, choose a type on the left, click where the street begins and then where it ends. Esc stops.", "With the Roads tool, choose a type on the left, click where the street begins and then where it ends. Esc stops."), Done::More(|s| s.roads, 1), Go::Tool(Tool::Roads)),
                step(tr("Go on from a white dot, the end of the street, and make a curve.", "Go on from a white dot, the end of the street, and make a curve."), Done::More(|s| s.roads, 2), Go::Tool(Tool::Roads)),
            ] },
            Lesson { id: "junction", title: tr("Junctions", "Junctions"), drawing: Some(Drawing::Junction), theory: vec![
                tr("You do not place a junction: it is made when a street crosses another or ends in it. Before the click you see it in green if it comes out well and in red if it does not, with a mark where it fails.", "You do not place a junction: it is made when a street crosses another or ends in it. Before the click you see it in green if it comes out well and in red if it does not, with a mark where it fails."),
                tr("It comes out badly when the angle is very sharp or another junction is too near. With two that are very near you are shown the ways to do them and you choose one.", "It comes out badly when the angle is very sharp or another junction is too near. With two that are very near you are shown the ways to do them and you choose one."),
                tr("Inside the junction there are invisible lanes that join one street to the other. If one is missing, the AI never turns there.", "Inside the junction there are invisible lanes that join one street to the other. If one is missing, the AI never turns there."),
            ], steps: vec![
                step(tr("Draw a street that crosses another one, and look at the colour before you click.", "Draw a street that crosses another one, and look at the colour before you click."), Done::More(|s| s.junctions, 1), Go::Tool(Tool::Roads)),
                step(tr("Select the junction and give it traffic lights, or change its crossings, in the properties on the right.", "Select the junction and give it traffic lights, or change its crossings, in the properties on the right."), Done::Made(&[|| tr("Traffic lights", "Traffic lights"), || tr("Edit junction", "Edit junction"), || tr("Zebra crossings", "Zebra crossings")]), Go::Tool(Tool::Select)),
                step(tr("Open Streets and buildings > Look over the junctions: it lists those that came out badly and puts them right.", "Open Streets and buildings > Look over the junctions: it lists those that came out badly and puts them right."), Done::Hand, act(Action::LookOver)),
            ] },
            Lesson { id: "move", title: tr("Moving and correcting", "Moving and correcting"), drawing: None, theory: vec![
                tr("With Move streets you hold a street and pull: it bends there. If you take a junction, it goes whole with all its streets, and the houses at the side go with them.", "With Move streets you hold a street and pull: it bends there. If you take a junction, it goes whole with all its streets, and the houses at the side go with them."),
                tr("A right click on a street has almost everything else: straighten it, change its type, put a speed bump, cut it or turn it round.", "A right click on a street has almost everything else: straighten it, change its type, put a speed bump, cut it or turn it round."),
                tr("Correct the streets before you put houses. It works afterwards too, but there is more to look over.", "Correct the streets before you put houses. It works afterwards too, but there is more to look over."),
            ], steps: vec![
                step(tr("Turn on Move streets and pull a street or a junction.", "Turn on Move streets and pull a street or a junction."), Done::Made(&[|| tr("Move streets", "Move streets")]), act(Action::MoveStreets)),
                step(tr("Right click on a street > Shape > Straighten the whole street.", "Right click on a street > Shape > Straighten the whole street."), Done::Made(&[|| tr("Straighten a street", "Straighten a street"), || tr("Straighten", "Straighten")]), Go::Tool(Tool::Select)),
            ] },
            Lesson { id: "zone", title: tr("A whole zone, or along a line", "A whole zone, or along a line"), drawing: None, theory: vec![
                tr("Streets of a zone draws the real streets of the part you mark, with their width and their direction, from OpenStreetMap. It needs the map to have its real place, and Internet.", "Streets of a zone draws the real streets of the part you mark, with their width and their direction, from OpenStreetMap. It needs the map to have its real place, and Internet."),
                tr("For a bus map it is better along a line: you choose the line, which part of it and up to what distance on each side. The tiles that are missing are added.", "For a bus map it is better along a line: you choose the line, which part of it and up to what distance on each side. The tiles that are missing are added."),
                tr("OpenStreetMap has mistakes. Go over the zone afterwards with the satellite picture: directions, avenues with a median and odd corners are what fails most.", "OpenStreetMap has mistakes. Go over the zone afterwards with the satellite picture: directions, avenues with a median and odd corners are what fails most."),
            ], steps: vec![
                step(tr("Open Streets and buildings > Streets of a zone, mark a few blocks and make them.", "Open Streets and buildings > Streets of a zone, mark a few blocks and make them."), Done::Made(&[|| tr("Streets of a zone", "Streets of a zone")]), act(Action::ZoneStreets)),
                step(tr("Look over the junctions of that zone.", "Look over the junctions of that zone."), Done::Hand, act(Action::LookOver)),
            ] },
        ] },
        Block { title: tr("2. Buildings", "2. Buildings"), lessons: vec![
            Lesson { id: "block", title: tr("How a block is made", "How a block is made"), drawing: Some(Drawing::Block), theory: vec![
                tr("In our towns the houses stand one against the other, on the line where the footway ends. That is why what is seen from the bus is a wall of fronts, not loose houses.", "In our towns the houses stand one against the other, on the line where the footway ends. That is why what is seen from the bus is a wall of fronts, not loose houses."),
                tr("Buildings of a zone does it for you: it follows the footway, puts the corners with their cut or their point, and uses photographs of real fronts of Argentina.", "Buildings of a zone does it for you: it follows the footway, puts the corners with their cut or their point, and uses photographs of real fronts of Argentina."),
                tr("Do it when the streets are ready. If you make the zone again, what you changed by hand is kept.", "Do it when the streets are ready. If you make the zone again, what you changed by hand is kept."),
            ], steps: vec![
                step(tr("Open Streets and buildings > Buildings of a zone, mark a block or two and make them.", "Open Streets and buildings > Buildings of a zone, mark a block or two and make them."), Done::Made(&[|| tr("Buildings of a zone…", "Buildings of a zone…")]), act(Action::ZoneBuildings)),
            ] },
            Lesson { id: "what", title: tr("You choose what goes where", "You choose what goes where"), drawing: None, theory: vec![
                tr("In the same window you paint the map with a brush, or a whole block with one click: low houses, houses of two floors, shops, factories, flats, empty plots or nothing.", "In the same window you paint the map with a brush, or a whole block with one click: low houses, houses of two floors, shops, factories, flats, empty plots or nothing."),
                tr("A rule that nearly always works: shops on the avenues and near the station, low houses inside, factories and depots by the railway and the big roads. An empty plot now and then makes it real.", "A rule that nearly always works: shops on the avenues and near the station, low houses inside, factories and depots by the railway and the big roads. An empty plot now and then makes it real."),
            ], steps: vec![
                step(tr("Paint an avenue with shops and the inside with houses, and make the zone again.", "Paint an avenue with shops and the inside with houses, and make the zone again."), Done::Made(&[|| tr("Buildings of a zone…", "Buildings of a zone…")]), act(Action::ZoneBuildings)),
                step(tr("Right click on a building > Change the building for, and choose another.", "Right click on a building > Change the building for, and choose another."), Done::Hand, Go::Tool(Tool::Select)),
            ] },
            Lesson { id: "things", title: tr("Signs, trees and everything else", "Signs, trees and everything else"), drawing: None, theory: vec![
                tr("The Objects tool has everything you have installed. A click places it, R turns it.", "The Objects tool has everything you have installed. A click places it, R turns it."),
                tr("What makes a corner be recognised is not much: the sign with the names of the streets, the pole, a tree, the kiosk. Put your time into the stops and the corners where the bus waits.", "What makes a corner be recognised is not much: the sign with the names of the streets, the pole, a tree, the kiosk. Put your time into the stops and the corners where the bus waits."),
                tr("Signs with your text makes the road signs of Argentina, and the signs of all the corners of a zone with their real streets and numbers.", "Signs with your text makes the road signs of Argentina, and the signs of all the corners of a zone with their real streets and numbers."),
            ], steps: vec![
                step(tr("Place an object: a tree, a bench, whatever you like.", "Place an object: a tree, a bench, whatever you like."), Done::Made(&[|| tr("Place object", "Place object"), || tr("Plant", "Plant"), || tr("Add object", "Add object")]), Go::Tool(Tool::Objects)),
                step(tr("Open Streets and buildings > Signs with your text and put a sign.", "Open Streets and buildings > Signs with your text and put a sign."), Done::Hand, act(Action::Signs)),
            ] },
        ] },
        Block { title: tr("3. Stops, lines and timetables", "3. Stops, lines and timetables"), lessons: vec![
            Lesson { id: "stop", title: tr("The stops", "The stops"), drawing: Some(Drawing::Stop), theory: vec![
                tr("A stop goes at the kerb, on the side of the doors: the right one here. One for each direction. The bus serves it if it is within 15 metres of its lane.", "A stop goes at the kerb, on the side of the doors: the right one here. One for each direction. The bus serves it if it is within 15 metres of its lane."),
                tr("The name is what the timetable and the screens use. Write it as people say it: Rivadavia and Nazca, Morón Station.", "The name is what the timetable and the screens use. Write it as people say it: Rivadavia and Nazca, Morón Station."),
                tr("GPS tracks to trace has the real lines of Buenos Aires with their stops, and puts them all at the side of the street with one button.", "GPS tracks to trace has the real lines of Buenos Aires with their stops, and puts them all at the side of the street with one button."),
            ], steps: vec![
                step(tr("With Game logic > Bus stops, put two stops on the same street, some blocks apart, and give them a name.", "With Game logic > Bus stops, put two stops on the same street, some blocks apart, and give them a name."), Done::More(|s| s.stops, 2), Go::Logic(LogicMode::Stops)),
                step(tr("Open Streets and buildings > GPS tracks to trace and look at the track of a line you know.", "Open Streets and buildings > GPS tracks to trace and look at the track of a line you know."), Done::Hand, act(Action::Trace)),
            ] },
            Lesson { id: "start", title: tr("Where one starts", "Where one starts"), drawing: None, theory: vec![
                tr("A start point is where your bus appears when you enter the map. Put one at each end of the line and one in the depot, on the lane and facing the way it drives.", "A start point is where your bus appears when you enter the map. Put one at each end of the line and one in the depot, on the lane and facing the way it drives."),
            ], steps: vec![
                step(tr("With Game logic > Start points, put one before the first stop.", "With Game logic > Start points, put one before the first stop."), Done::Has(|s| s.start), Go::Logic(LogicMode::Start)),
            ] },
            Lesson { id: "line", title: tr("The line and its trips", "The line and its trips"), drawing: Some(Drawing::Line), theory: vec![
                tr("It is a chain. The line is the 236. A trip is one way of it with its stops in order: Morón to Laferrere. The way back is another trip.", "It is a chain. The line is the 236. A trip is one way of it with its stops in order: Morón to Laferrere. The way back is another trip."),
                tr("You click the stops in order and the way is found along the streets. If it says there is none, a street between two stops is not joined, or its direction is the other one.", "You click the stops in order and the way is found along the streets. If it says there is none, a street between two stops is not joined, or its direction is the other one."),
                tr("The destination on the bus's sign comes from the depot file (.hof). It is made in Transit > Depot files, and goes in each bus's folder.", "The destination on the bus's sign comes from the depot file (.hof). It is made in Transit > Depot files, and goes in each bus's folder."),
            ], steps: vec![
                step(tr("In Transit > Lines and timetable make a line and a trip, and click its stops.", "In Transit > Lines and timetable make a line and a trip, and click its stops."), Done::Has(|s| s.routed), Go::Lines),
            ] },
            Lesson { id: "times", title: tr("The timetable", "The timetable"), drawing: None, theory: vec![
                tr("A tour is the day of one bus: it goes, rests, comes back. If a line has a departure every 10 minutes and the round takes an hour and a half, it needs 9 or 10 buses, and that many tours.", "A tour is the day of one bus: it goes, rests, comes back. If a line has a departure every 10 minutes and the round takes an hour and a half, it needs 9 or 10 buses, and that many tours."),
                tr("In Tours and times you can put the real timetable, for 377 lines, or one bus every so many minutes. It works out how many buses are needed.", "In Tours and times you can put the real timetable, for 377 lines, or one bus every so many minutes. It works out how many buses are needed."),
                tr("The tours you do not drive are driven by the AI, with buses from the depot. Without a depot the line is empty.", "The tours you do not drive are driven by the AI, with buses from the depot. Without a depot the line is empty."),
            ], steps: vec![
                step(tr("In Tours and times put the real timetable or the one made for you.", "In Tours and times put the real timetable or the one made for you."), Done::Has(|s| s.tour), Go::Lines),
                step(tr("Give the tours a depot with buses.", "Give the tours a depot with buses."), Done::Has(|s| s.depot), Go::Traffic),
            ] },
            Lesson { id: "ai", title: tr("Other lines go by too", "Other lines go by too"), drawing: Some(Drawing::Light), theory: vec![
                tr("In a real avenue six or seven lines go by. Buses of the AI puts them for you: the lines that run through your map, with their stops and their real departures.", "In a real avenue six or seven lines go by. Buses of the AI puts them for you: the lines that run through your map, with their stops and their real departures."),
                tr("Every bus that is driven costs the computer a lot: the inside, the sounds, the scripts. That is why they go as a light copy: the same model outside, with black windows and nothing inside. Yours, the one you drive, stays whole.", "Every bus that is driven costs the computer a lot: the inside, the sounds, the scripts. That is why they go as a light copy: the same model outside, with black windows and nothing inside. Yours, the one you drive, stays whole."),
            ], steps: vec![
                step(tr("Open Transit > Buses of the AI, choose a line and put it on the map.", "Open Transit > Buses of the AI, choose a line and put it on the map."), Done::Made(&[|| tr("Buses of the AI", "Buses of the AI")]), act(Action::Ambience)),
            ] },
        ] },
        Block { title: tr("4. Checking, trying and publishing", "4. Checking, trying and publishing"), lessons: vec![
            Lesson { id: "check", title: tr("Checking the map", "Checking the map"), drawing: None, theory: vec![
                tr("Check map looks for what goes wrong in the game: files that are missing, stops nobody reaches, trips without a way, junctions with a gap. Nearly all of it is put right with one click.", "Check map looks for what goes wrong in the game: files that are missing, stops nobody reaches, trips without a way, junctions with a gap. Nearly all of it is put right with one click."),
                tr("Do it before each test drive. What is red breaks something; what is yellow is worth a look.", "Do it before each test drive. What is red breaks something; what is yellow is worth a look."),
            ], steps: vec![
                step(tr("Run Try it > Check map and leave no error.", "Run Try it > Check map and leave no error."), Done::Checked, Go::Check),
            ] },
            Lesson { id: "try", title: tr("Trying the AI without leaving", "Trying the AI without leaving"), drawing: None, theory: vec![
                tr("The button beside the one that opens openOMSI makes cars, buses and people move here, on your streets. In a minute you see what in the game would take you half an hour: a car that stops for nothing, a turn nobody takes, a bus that leaves its lane.", "The button beside the one that opens openOMSI makes cars, buses and people move here, on your streets. In a minute you see what in the game would take you half an hour: a car that stops for nothing, a turn nobody takes, a bus that leaves its lane."),
                tr("If one stays still for long, the window says where. It is nearly always a junction with a lane that is not joined or two streets that give way to each other.", "If one stays still for long, the window says where. It is nearly always a junction with a lane that is not joined or two streets that give way to each other."),
            ], steps: vec![
                step(tr("Go to a junction and try the AI for a minute.", "Go to a junction and try the AI for a minute."), Done::Tried, act(Action::TryAi)),
            ] },
            Lesson { id: "drive", title: tr("Driving it", "Driving it"), drawing: None, theory: vec![
                tr("Drive the whole line, both ways, before you publish. From the bus you see what from above you do not: a kerb that sticks out, a tree on the lane, a stop that cannot be reached.", "Drive the whole line, both ways, before you publish. From the bus you see what from above you do not: a kerb that sticks out, a tree on the lane, a stop that cannot be reached."),
                tr("If it goes slowly, look at what you put many of: buildings with big textures and trees weigh most. In View > Tiles loaded at once you choose how much of the map the editor holds.", "If it goes slowly, look at what you put many of: buildings with big textures and trees weigh most. In View > Tiles loaded at once you choose how much of the map the editor holds."),
            ], steps: vec![
                step(tr("Start openOMSI with F5 and drive your line.", "Start openOMSI with F5 and drive your line."), Done::Driven, Go::Play),
            ] },
            Lesson { id: "share", title: tr("Publishing it", "Publishing it"), drawing: None, theory: vec![
                tr("File > Export map for sharing makes one package with the map and what it uses. Its readme file lists what comes from mods and what is needed of OMSI 2.", "File > Export map for sharing makes one package with the map and what it uses. Its readme file lists what comes from mods and what is needed of OMSI 2."),
                tr("What another person made is theirs: ask, or say where it is downloaded instead of putting it in. And write who made each thing: people who are named help again.", "What another person made is theirs: ask, or say where it is downloaded instead of putting it in. And write who made each thing: people who are named help again."),
                tr("Try the package in a clean installation, or ask a friend to, before you give it to everybody. In the text say the version, what it needs and what is not finished.", "Try the package in a clean installation, or ask a friend to, before you give it to everybody. In the text say the version, what it needs and what is not finished."),
            ], steps: vec![
                step(tr("Export your map.", "Export your map."), Done::Hand, act(Action::Export)),
                hand(tr("Try the package where your files are not.", "Try the package where your files are not.")),
            ] },
        ] },
    ]
}

/// The tutorial as a page in Spanish (`docs/TUTORIAL_ES.md`), whatever the program speaks.
#[cfg(test)]
pub fn page() -> String {
    let es = crate::i18n::table(crate::i18n::from_code("es"));
    let t = |s: &'static str| es.get(s).copied().unwrap_or(s);
    let mut out = format!("# {}\n\n{}\n", t(tr("Tutorial of Open Agus", "Tutorial of Open Agus")), t(tr("The same that opens in Help > Tutorial, where each step is ticked by itself when you do it.", "The same that opens in Help > Tutorial, where each step is ticked by itself when you do it.")));
    for b in all() {
        out += &format!("\n## {}\n", t(b.title));
        for l in b.lessons {
            out += &format!("\n### {}\n\n", t(l.title));
            for p in l.theory { out += &format!("{}\n\n", t(p)) }
            out += &format!("**{}**\n\n", t(tr("Now you", "Now you")));
            for s in l.steps { out += &format!("- [ ] {}\n", t(s.text)) }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every lesson has something to read and something to do, under a name of its own; the
    /// page in Spanish is this one (`WRITE_PAGE=1` writes it).
    #[test]
    fn the_page_is_the_window() {
        let mut ids = std::collections::HashSet::new();
        for b in all() { for l in b.lessons { assert!(ids.insert(l.id) && !l.theory.is_empty() && !l.steps.is_empty(), "{}", l.id) } }
        let to = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/TUTORIAL_ES.md");
        if std::env::var("WRITE_PAGE").is_ok() { std::fs::write(&to, page()).unwrap() }
        assert_eq!(std::fs::read_to_string(&to).unwrap_or_default().replace("\r\n", "\n"), page(), "run it with WRITE_PAGE=1");
    }
}
