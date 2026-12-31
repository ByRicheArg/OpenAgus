//! Where each photograph is on the sheet of walls and roofs, and how many metres its width shows.
//! (Made with the sheet; not written by hand.)

pub type Place = ([f32; 4], f64);

pub const SIDE: f32 = 2048.0;
pub const GRIS: Place = ([0.0, 0.0, 512.0, 512.0], 6.0);
pub const BLANCA: Place = ([512.0, 0.0, 512.0, 512.0], 7.0);
pub const LADRILLO: Place = ([1024.0, 0.0, 512.0, 512.0], 6.0);
pub const REVOQUE: Place = ([1536.0, 0.0, 512.0, 512.0], 3.6);
pub const MEMBRANA: Place = ([0.0, 512.0, 512.0, 512.0], 8.0);
pub const BALDOSON: Place = ([512.0, 512.0, 512.0, 512.0], 7.2);
pub const CARPETA: Place = ([1024.0, 512.0, 512.0, 512.0], 6.0);
pub const TEJA: Place = ([1536.0, 512.0, 512.0, 512.0], 5.2);
pub const CHAPA: Place = ([0.0, 1024.0, 512.0, 512.0], 2.9);
pub const LADRILLO_VIEJO: Place = ([512.0, 1024.0, 512.0, 512.0], 3.4);
pub const PELADA: Place = ([1024.0, 1024.0, 512.0, 512.0], 5.0);
pub const AIRE: Place = ([1536.0, 1024.0, 256.0, 192.0], 0.8);
pub const CLARO: Place = ([1792.0, 1024.0, 128.0, 128.0], 2.0);
pub const CEMENTO: Place = ([1920.0, 1024.0, 128.0, 128.0], 2.0);
pub const NEGRO: Place = ([1792.0, 1152.0, 128.0, 128.0], 2.0);
pub const METAL: Place = ([1920.0, 1152.0, 64.0, 64.0], 1.0);
pub const PAREDON: Place = ([0.0, 1536.0, 1024.0, 371.0], 8.0);
pub const PORTON: Place = ([1024.0, 1536.0, 512.0, 437.0], 3.4);
pub const VALLADO: Place = ([1536.0, 1536.0, 512.0, 336.0], 3.2);
pub const VISTO: Place = ([1536.0, 1216.0, 512.0, 286.0], 4.2);
