use std::collections::HashSet;
use std::error::Error;
use std::io::{Write, stdin, stdout};
use std::sync::{Arc, Mutex};

use midir::{Ignore, MidiInput};

#[derive(Debug)]
struct ActiveNotes {
    notes: HashSet<u8>,
}

impl ActiveNotes {
    fn new() -> Self {
        Self {
            notes: HashSet::new(),
        }
    }

    fn note_on(&mut self, note: u8) {
        self.notes.insert(note);
    }

    fn note_off(&mut self, note: u8) {
        self.notes.remove(&note);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inversion {
    RootPosition,
    First,
    Second,
}

#[derive(Debug)]
pub struct ChordTemplate {
    pub name: &'static str,
    pub intervals: HashSet<u8>,
}

#[derive(Debug)]
pub struct Interpretation {
    pub root: u8,
    pub chord_name: &'static str,
    pub inversion: Option<Inversion>,
}

pub fn detect_inversion(root: u8, midi_notes: &[u8]) -> Option<Inversion> {
    let bass_pc = lowest_pitch_class(midi_notes);
    let interval = (bass_pc + 12 - root) % 12;

    match interval {
        0 => Some(Inversion::RootPosition),
        3 | 4 => Some(Inversion::First),
        6 | 7 => Some(Inversion::Second),
        _ => None,
    }
}

fn lowest_pitch_class(midi_notes: &[u8]) -> u8 {
    let lowest = midi_notes.iter().min().copied().unwrap();
    normalize_pitch_class(lowest)
}

fn normalize_active_notes_to_pitch_class(active_notes: &HashSet<u8>) -> HashSet<u8> {
    active_notes
        .iter()
        .map(|&note| normalize_pitch_class(note))
        .collect()
}

fn normalize_pitch_class(note: u8) -> u8 {
    note % 12
}

fn chord_templates() -> Vec<ChordTemplate> {
    vec![
        ChordTemplate {
            name: "Major",
            intervals: HashSet::from([0, 4, 7]),
        },
        ChordTemplate {
            name: "Minor",
            intervals: HashSet::from([0, 3, 7]),
        },
        ChordTemplate {
            name: "Diminished",
            intervals: HashSet::from([0, 3, 6]),
        },
        ChordTemplate {
            name: "Augmented",
            intervals: HashSet::from([0, 4, 8]),
        },
        ChordTemplate {
            name: "Dominant 7",
            intervals: HashSet::from([0, 4, 7, 10]),
        },
        ChordTemplate {
            name: "Major 7",
            intervals: HashSet::from([0, 4, 7, 11]),
        },
        ChordTemplate {
            name: "Minor 7",
            intervals: HashSet::from([0, 3, 7, 10]),
        },
    ]
}

fn detect_chords(midi_notes: &HashSet<u8>) -> Vec<Interpretation> {
    if midi_notes.len() < 3 {
        return Vec::new();
    }

    let pitch_classes = normalize_active_notes_to_pitch_class(midi_notes);
    let templates = chord_templates();
    let mut interpretations = Vec::new();

    for &candidate_note in &pitch_classes {
        let intervals = intervals_from_root(&pitch_classes, candidate_note);

        for template in &templates {
            if intervals == template.intervals {
                let midi_notes_hashset = Vec::from_iter(midi_notes.iter().copied());
                let inversion = detect_inversion(candidate_note, &midi_notes_hashset);

                interpretations.push(Interpretation {
                    root: candidate_note,
                    chord_name: template.name,
                    inversion: inversion,
                });
            }
        }
    }
    interpretations
}

fn intervals_from_root(pitch_classes: &HashSet<u8>, root: u8) -> HashSet<u8> {
    pitch_classes
        .iter()
        .map(|&pc| (pc + 12 - root) % 12)
        .collect()
}

fn main() {
    match run() {
        Ok(_) => (),
        Err(err) => println!("Error: {}", err),
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut input = String::new();

    let mut midi_in = MidiInput::new("midir reading input")?;
    midi_in.ignore(Ignore::None);

    // Get an input port (read from console if multiple are available)
    let in_ports = midi_in.ports();
    let in_port = match in_ports.len() {
        0 => return Err("no input port found".into()),
        1 => {
            println!(
                "Choosing the only available input port: {}",
                midi_in.port_name(&in_ports[0]).unwrap()
            );
            &in_ports[0]
        }
        _ => {
            println!("\nAvailable input ports:");
            for (i, p) in in_ports.iter().enumerate() {
                println!("{}: {}", i, midi_in.port_name(p).unwrap());
            }
            print!("Please select input port: ");
            stdout().flush()?;
            let mut input = String::new();
            stdin().read_line(&mut input)?;
            in_ports
                .get(input.trim().parse::<usize>()?)
                .ok_or("invalid input port selected")?
        }
    };

    let active_notes = Arc::new(Mutex::new(ActiveNotes::new()));
    let active_notes = Arc::clone(&active_notes);

    println!("\nOpening connection");
    let in_port_name = midi_in.port_name(in_port)?;

    // _conn_in needs to be a named parameter, because it needs to be kept alive until the end of the scope
    let _conn_in = midi_in.connect(
        in_port,
        "midir-read-input",
        move |_, message, _| {
            if message.len() < 3 {
                return;
            }
            let status = message[0] & 0xF0;
            let note = message[1];
            let velocity = message[2];

            let mut state = active_notes.lock().unwrap();
            let interpretations = detect_chords(&state.notes);

            if interpretations.len() > 0 {
                println!("{:#?}\n", interpretations)
            }

            match status {
                0x90 => {
                    if velocity == 0 {
                        state.note_off(note);
                        println!("Note Off : {}", note);
                    } else {
                        state.note_on(note);
                        print!("Note On: {}", note)
                    }
                }
                0x80 => {
                    state.note_off(note);
                    println!("Note Off : {}", note);
                }
                _ => {}
            }

            println!("Active notes : {:?}\n", state.notes);
        },
        (),
    )?;

    println!(
        "Connection open, reading input from '{}' (press enter to exit) ...",
        in_port_name
    );

    input.clear();
    stdin().read_line(&mut input)?; // wait for next enter key press

    println!("Closing connection");
    Ok(())
}
