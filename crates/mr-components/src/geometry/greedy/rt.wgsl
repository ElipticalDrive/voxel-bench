// Geometry `greedy` / `naive` on rayquery-gpu: the quads as two triangles each in one BLAS per
// chunk; the RT cores resolve everything, the shader only decodes the quad that was hit
// into a `Hit`. `shadow`: any hit ends the query, no facing is culled. Through a culling
// (`RT_CULLED`) each candidate's face direction is checked against its chunk's kept ones.

// The quad of a hit's primitive in instance `custom`.
fn g_rt_quad(custom: u32, primitive: u32) -> u32 {
    return chunk_info[rt_slot(custom)].x + primitive / 2u;
}

fn g_rt_trace(o: vec3<f32>, d: vec3<f32>, max_t: f32, shadow: bool) -> Hit {
    var res: Hit;
    res.hit = false;
    let base = select(rt_flags(), RAY_FLAG_TERMINATE_ON_FIRST_HIT, shadow);
    var rq: ray_query;
    if (RT_CULLED) {
        rayQueryInitialize(&rq, acc, RayDesc(base | RAY_FLAG_FORCE_NO_OPAQUE, 0xffu, 0.0, max_t, o, d));
        while (rayQueryProceed(&rq)) {
            let c = rayQueryGetCandidateIntersection(&rq);
            if (c.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { continue; }
            let face = (geo[g_rt_quad(c.instance_custom_data, c.primitive_index) * 2u] >> 25u) & 7u;
            if (rt_keeps(c.instance_custom_data, face)) {
                rayQueryConfirmIntersection(&rq);
            }
        }
    } else {
        rayQueryInitialize(&rq, acc, RayDesc(base | RAY_FLAG_FORCE_OPAQUE, 0xffu, 0.0, max_t, o, d));
        rayQueryProceed(&rq);
    }
    let h = rayQueryGetCommittedIntersection(&rq);
    if (h.kind != RAY_QUERY_INTERSECTION_TRIANGLE) { return res; }
    res.hit = true;
    res.t = h.t;
    if (shadow) { return res; }
    let qi = g_rt_quad(h.instance_custom_data, h.primitive_index);
    let w0 = geo[qi * 2u];
    let face = (w0 >> 25u) & 7u;
    let a = face / 2u;
    // The cell behind the face: on the face plane along the normal, floor elsewhere.
    let p = o + d * h.t;
    res.cell = vec3<i32>(floor(p));
    res.cell[a] = i32(round(p[a])) - select(0, 1, (face & 1u) == 0u);
    res.axis = a;
    res.block = geo[qi * 2u + 1u] & 0xffffu;
    return res;
}
