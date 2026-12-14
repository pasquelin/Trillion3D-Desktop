//! The codes of the domain `geometry`: a closed list, and `ALL` holds it. Each error of the
//! building of a mesh gives one (its `code`, by [`t3dd_base::HasErrorCode`]);
//! [`PRECISION_LOWERED`] is the code of a note of the build report, never of a refusal.

t3dd_base::error_codes! {
    /// The mesh holds no vertex, no triangle, or no part.
    pub EMPTY = "geometry.empty";
    /// The count of the indices, of a part or of the mesh, is not a multiple of three.
    pub INDICES_NOT_TRIANGLES = "geometry.indices_not_triangles";
    /// An index names a vertex past the last one: the error gives the index and the count of the
    /// vertices.
    pub INDEX_OUT_OF_RANGE = "geometry.index_out_of_range";
    /// An attribute (normals, tangents, a set of texture coordinates, colours) does not have one
    /// value per vertex: the error names it.
    pub ATTRIBUTE_LENGTH_MISMATCH = "geometry.attribute_length_mismatch";
    /// More sets of texture coordinates than the format of a vertex holds.
    pub TOO_MANY_UV_SETS = "geometry.too_many_uv_sets";
    /// A part reaches past the indices of the mesh, or two parts share indices.
    pub PART_OUT_OF_RANGE = "geometry.part_out_of_range";
    /// A position, a normal, a tangent, a texture coordinate or a colour is not a finite number.
    pub NOT_FINITE = "geometry.not_finite";
    /// A normal or a tangent of length zero: it gives no direction to encode.
    pub DIRECTION_ZERO = "geometry.direction_zero";
    /// The limits of a meshlet are outside what the format holds: at least three vertices and
    /// one triangle, at most 256 vertices (a local index of 8 bits) and 128 triangles (the field
    /// of the visibility buffer).
    pub LIMITS_OUT_OF_RANGE = "geometry.limits_out_of_range";
    /// The precision of the positions asked is not a finite number above zero.
    pub PRECISION_OUT_OF_RANGE = "geometry.precision_out_of_range";
    /// The weight of the spread of the normals in the growth of a meshlet is not a number from 0
    /// to 1.
    pub CONE_WEIGHT_OUT_OF_RANGE = "geometry.cone_weight_out_of_range";
    /// The most triangles of a basic shape is under twelve, the triangles of a box: not even a box
    /// would be made.
    pub MAX_SHAPE_TRIANGLES_OUT_OF_RANGE = "geometry.max_shape_triangles_out_of_range";
    /// A basic shape whose dimensions are not finite numbers above zero, whose subdivisions are
    /// fewer than the shape needs, or would make more triangles than the build allows.
    pub SHAPE_INVALID = "geometry.shape_invalid";
    /// The mesh holds more vertices, triangles or meshlets than a 32-bit start addresses.
    pub TOO_LARGE = "geometry.too_large";
    /// The grid of the mesh was made coarser than the precision asked, so that one triangle fits
    /// the 16 bits of a meshlet, or the whole mesh the 32 bits of an origin: the report gives the
    /// step obtained. A note of the build report, never a refusal.
    pub PRECISION_LOWERED = "geometry.precision_lowered";
}

#[cfg(test)]
mod tests {
    /// Each code of the list is in the domain `geometry`, and none is there twice.
    #[test]
    fn codes_are_distinct_and_in_the_domain_geometry() {
        t3dd_base::test_support::codes_are_distinct_in(super::ALL, "geometry");
    }
}
