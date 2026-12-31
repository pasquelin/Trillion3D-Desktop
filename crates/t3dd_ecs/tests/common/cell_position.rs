//! The cell of an entity and the declaration of its position, the same in the worlds of the
//! lots L4 and L5: written once, each world naming the cell in its own module.

/// Declares `Cell`, the cell of an entity, a key that groups the rows of its archetype, of the
/// stable name `$cell_name`; and declares the `Position` in scope as a type the scene writes, of
/// the role `authored`, marked row by row.
macro_rules! cell_and_position {
    ($cell_name:literal) => {
        /// The cell of an entity, a key that groups the rows of its archetype.
        #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, t3dd_reflect::Reflect)]
        #[reflect(name = $cell_name)]
        pub struct Cell(pub u32);

        impl t3dd_ecs::GroupKey for Cell {
            fn group_value(&self) -> u128 {
                u128::from(self.0)
            }
        }

        impl t3dd_ecs::Component for Cell {
            const DECL: &'static t3dd_ecs::ComponentDecl =
                &t3dd_ecs::ComponentDecl::of_cloneable::<Cell>().with_group_key::<Cell>();
        }

        /// Marked row by row: a type the scene writes.
        impl t3dd_ecs::Component for Position {
            const DECL: &'static t3dd_ecs::ComponentDecl =
                &t3dd_ecs::ComponentDecl::of_cloneable::<Position>()
                    .with_role(t3dd_ecs::Role::Authored)
                    .with_tracking(t3dd_ecs::Tracking::Rows);
        }
    };
}

pub(crate) use cell_and_position;
