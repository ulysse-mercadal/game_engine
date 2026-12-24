//! What an AI starts to use the editor, see the library.

use ai_link::{Client, Place, serve};
use std::error::Error;
use std::io::{stdin, stdout};

fn main() -> Result<(), Box<dyn Error>> {
    let folder = Place::folder().ok_or("the user has no folder")?;
    let mut client = Client::new(folder);
    Ok(serve(stdin().lock(), stdout().lock(), &mut client)?)
}
