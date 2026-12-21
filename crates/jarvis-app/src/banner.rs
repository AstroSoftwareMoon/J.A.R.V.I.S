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
        // Gradient from deep blue to arc-reactor cyan.
        let g = 120 + (i as u8).saturating_mul(22);
        println!("{}", line.truecolor(0, g, 255).bold());
    }
    println!("   {}", "Just A Rather Very Intelligent System".truecolor(120, 200, 255).italic());
    println!("   {}\n", subtitle.truecolor(90, 140, 170));
}
