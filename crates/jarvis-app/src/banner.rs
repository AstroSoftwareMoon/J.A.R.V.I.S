//! Terminal banner.

use owo_colors::OwoColorize;

pub const ASCII: &str = r#"
       ██╗    █████╗    ██████╗   ██╗   ██╗  ██╗  ███████╗
       ██║   ██╔══██╗   ██╔══██╗  ██║   ██║  ██║  ██╔════╝
       ██║   ███████║   ██████╔╝  ██║   ██║  ██║  ███████╗
  ██   ██║   ██╔══██║   ██╔══██╗  ╚██╗ ██╔╝  ██║  ╚════██║
  ╚█████╔╝██╗██║  ██║██╗██║  ██║██╗╚████╔╝██╗██║██╗███████║██╗
   ╚════╝ ╚═╝╚═╝  ╚═╝╚═╝╚═╝  ╚═╝╚═╝ ╚═══╝ ╚═╝╚═╝╚═╝╚══════╝╚═╝"#;

pub fn print(subtitle: &str) {
    for (i, line) in ASCII.lines().enumerate() {
        // Aurora gradient: teal to mint.
        let k = i as u8;
        println!("{}", line.truecolor(60 + k * 14, 190 + k * 8, 200 - k * 4).bold());
    }
    println!("   {}", "asistente personal de IA · personal AI assistant".truecolor(150, 235, 205).italic());
    println!("   {}\n", subtitle.truecolor(90, 140, 170));
}
