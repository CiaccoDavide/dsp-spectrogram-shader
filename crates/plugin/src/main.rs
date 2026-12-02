use nih_plug::prelude::*;
use spectro_blur::SpectroBlur;

fn main() {
    nih_export_standalone::<SpectroBlur>();
}
