//! The library of the example: the code of the game the program and its tests share. The
//! program (`main.rs`) starts the engine with the modules of its generated list, which names the
//! module of the game at the path its manifest gives (`world_demo::MODULE`); the tests reach the
//! same code here. The module of the game serves the output stage of trial (`output_stage`).

pub mod output_stage;
pub mod world_demo;
