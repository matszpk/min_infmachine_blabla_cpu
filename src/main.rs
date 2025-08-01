use min_infmachine::*;
use min_infmachine_lltk::builder::*;
use min_infmachine_lltk::handler_builder::*;
use min_infmachine_lltk::table_opt::*;
use min_infmachine_lltk::*;

use std::cell::Cell;

thread_local! {
    static GCOUNTER: Cell<u128> = Cell::new(0);
    static MACRO_GCOUNTER: Cell<u128> = Cell::new(0);
}

pub(crate) fn get_inc_gcounter() -> u128 {
    let old = GCOUNTER.get();
    GCOUNTER.set(old + 1);
    old
}

pub(crate) fn get_gcounter() -> u128 {
    GCOUNTER.get()
}

pub fn anon_local_labels(b: &mut MIStdSVHBuilder) -> LocalLabels<MIStdSVHBuilder, String> {
    let label = format!("__anon_{}__", get_inc_gcounter());
    let mut l = LocalLabels::new(b, &label);
    l.l("__start__");
    l
}

pub fn next_start() -> String {
    format!("__anon_{}__:__start__", get_gcounter())
}

pub fn to_start(b: &mut MIStdSVHBuilder, tb: bool) {
    let bb = minf_db(tb);
    b.i(bb);
    b.i((bb, 1isize, 0isize)); // go to start of mem_address
}

pub fn back_to_one(b: &mut MIStdSVHBuilder, tb: bool) {
    let bb = minf_db(tb);
    let br = minf_dr(tb);
    b.i(br);
    b.i((bb, MINF_MR, -1isize, 1isize));
}

pub fn forward_to_one(b: &mut MIStdSVHBuilder, tb: bool) {
    let rf = minf_drf(tb);
    let bb = minf_db(tb);
    b.i(rf);
    b.i((rf, bb, 0isize, 1isize));
}

pub fn inc_mem_address(b: &mut MIStdSVHBuilder) {
    let mut l = anon_local_labels(b);
    l.l("loop0");
    l.i(MINF_MAR); // read mem_address
    l.i((MINF_MARW1, MINF_MARW0, l.t("end"), 1isize)); // flip bit
    l.i((MINF_MARF, l.t("loop0")));
    l.l("end");
    to_start(b, false);
}

pub fn dec_mem_address(b: &mut MIStdSVHBuilder) {
    let mut l = anon_local_labels(b);
    l.l("loop0");
    l.i(MINF_MAR); // read mem_address
    l.i((MINF_MARW1, MINF_MARW0, 1isize, l.t("end"))); // flip bit
    l.i((MINF_MARF, l.t("loop0")));
    l.l("end");
    b.i((MINF_MAB, 1isize, 0isize));
}

// from_end - start from end of previous pack
// to_end - go to end of this pack, otherwise skip all pack (to start next pack).
pub fn skip_pack_forward(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    field_num: usize,
    from_end: bool,
    to_end: bool,
) {
    let mut l = anon_local_labels(b);
    let drf = minf_drf(tb);
    let db = minf_db(tb);
    if from_end {
        l.i(drf);
    }
    l.l("loop0");
    for _ in 0..field_num {
        l.i(drf);
    }
    l.i(drf); // read end
    l.i((
        MINF_MR,
        if to_end { db } else { MINF_MR },
        l.t("loop0"),
        1isize,
    ));
}

// from_end - start from end of next pack
// to_end - go to end of previous pack, otherwise go to stack this pack.
// position must be at end of pack
pub fn skip_pack_backward(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    field_num: usize,
    from_end: bool,
    to_end: bool,
) {
    let mut l = anon_local_labels(b);
    let db = minf_db(tb);
    let dr = minf_dr(tb);
    let drf = minf_drf(tb);
    if !from_end {
        l.i(db);
    }
    l.l("loop0");
    for _ in 0..field_num {
        l.i(db);
    }
    l.i(db);
    l.i((dr, 2isize, 1isize)); // if start then go to end
    l.i((
        MINF_MR,
        if to_end { MINF_MR } else { drf },
        l.t("loop0"),
        1isize,
    ));
}

pub fn skip_pack_backward_with_sec_pack(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    field_num: usize,
    from_end: bool,
    to_end: bool,
) {
    let mut l = anon_local_labels(b);
    let db = minf_db(tb);
    let dr = minf_dr(tb);
    let drf = minf_drf(tb);
    let eb = minf_db(!tb);
    if !from_end {
        l.i(db);
    }
    l.l("loop0");
    l.i(eb);
    for _ in 0..field_num {
        l.i(db);
    }
    l.i(db);
    l.i((dr, 2isize, 1isize)); // if start then go to end
    l.i((
        MINF_MR,
        if to_end { MINF_MR } else { drf },
        l.t("loop0"),
        1isize,
    ));
}

// input_state_num = 1, output_state_num = 1
pub fn copy_pack(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    revdir: bool,
    field_num: usize,
    field_src: usize,
    field_dest: usize,
) {
    let mut l = anon_local_labels(b);
    let drf = minf_drf(tb);
    let db = minf_db(tb);
    let dr = minf_dr(tb);
    let (drw0, drw1) = (minf_drw0(tb), minf_drw1(tb));
    assert_ne!(field_src, field_dest);
    assert!(field_src < field_num);
    assert!(field_dest < field_num);
    let mut fno = if revdir { field_num } else { 0 };
    l.l("loop0");
    if fno < field_src {
        for _ in fno..field_src {
            l.i(drf);
        }
    } else if fno > field_src {
        for _ in field_src..fno {
            l.i(db);
        }
    }
    fno = field_src;
    if field_src < field_dest {
        // use read_forward
        l.i(drf);
        fno += 1;
    } else {
        l.i(dr);
    }
    if fno == field_dest {
        assert_eq!(field_src + 1, field_dest);
        l.i((drw0, drw1));
    } else {
        let forkl = l.t("fork");
        if fno < field_dest {
            l.i(MinInfBInstrSV::new([(
                drf,
                (forkl.clone(), 0usize, 2usize),
                (forkl.clone(), 1usize, 2usize),
            )]));
            fno += 1;
        } else {
            l.i(MinInfBInstrSV::new([(
                db,
                (forkl.clone(), 0usize, 2usize),
                (forkl.clone(), 1usize, 2usize),
            )]));
            fno -= 1;
        }
        l.switch(2);
        l.l("fork");
        if fno < field_dest {
            for _ in fno..field_dest {
                l.i(drf);
            }
        } else if fno > field_dest {
            for _ in field_dest..fno {
                l.i(db);
            }
        }
        fno = field_dest;
        let endfork = l.t("endfork");
        l.i(MinInfBInstrSV::new([
            (drw0, (endfork.clone(), 0usize, 1usize)),
            (drw1, (endfork, 0usize, 1usize)),
        ]));
        l.switch(1);
        l.l("endfork");
    }
    if revdir {
        for _ in 0..fno {
            l.i(db);
        }
        l.i(db);
        l.i((dr, l.t("end"), 1isize)); // read previous end mark
        l.i((MINF_MR, l.t("loop0"), 1isize));
    } else {
        for _ in fno..field_num + 1 {
            l.i(drf);
        }
        l.i((MINF_MR, l.t("loop0"), 1isize));
    }
    l.l("end");
}

// move fields: field[(X+1)%field_num] = field[X]
pub fn rotl_fields_pack(b: &mut MIStdSVHBuilder, tb: bool, field_num: usize) {
    let mut l = anon_local_labels(b);
    let drf = minf_drf(tb);
    let db = minf_db(tb);
    let dr = minf_dr(tb);
    let (drw0, drw1) = (minf_drw0(tb), minf_drw1(tb));
    let (erw0, erw1) = (minf_drw0(!tb), minf_drw1(!tb));
    assert_ne!(0, field_num);
    l.l("loop");
    for _ in 0..field_num - 1 {
        l.i(drf);
    }
    l.i(dr);
    l.i((erw0, erw1));
    for _ in 0..field_num - 1 {
        l.i(db);
    }
    l.i(erw0);
    l.i((drw0, drw1));
    if field_num > 1 {
        l.i((drf, 1isize, 2isize));
    } else {
        l.i(drf);
    }
    for i in 1..field_num {
        l.i((drw0, 2isize));
        l.i((drw1, 1isize));
        if i + 1 < field_num {
            l.i((drf, 1isize, 2isize));
        } else {
            l.i(drf);
        }
    }
    l.i(drf);
    l.i((MINF_MR, l.t("loop"), 1isize));
}

// change only needed bits at stop after last processed bit.
// input_state_num = 1, output_state_num = 2
fn xxc_fast_pack<IntoRel>(
    b: &mut MIStdSVHBuilder,
    inc: bool,
    tb: bool,
    field_num: usize,
    field0: usize,
    jumps: &[IntoRel],
) where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
{
    let mut l = anon_local_labels(b);
    let drf = minf_drf(tb);
    let dr = minf_dr(tb);
    let (drw0, drw1) = (minf_drw0(tb), minf_drw1(tb));
    assert!(field0 < field_num);
    l.switch(1);
    l.l("loop0");
    for _ in 0..field0 {
        l.i(drf);
    }
    l.i(dr);
    if inc {
        l.i((drw1, drw0, l.t("endloop0"), 1isize));
    } else {
        l.i((drw1, drw0, 1isize, l.t("endloop0")));
    }
    for _ in field0 + 1..field_num {
        l.i(drf);
    }
    l.i(drf);
    l.i(drf); // end mark
    if jumps.is_empty() {
        // if end then jump to end
        l.i(MinInfBInstrSV::new([(
            MINF_MR,
            l.t("loop0"),
            (l.t("end"), 1usize, 2),
        )]));
    } else {
        // if end then jump to jumps[1]
        l.i(MinInfBInstrSV::new([(
            MINF_MR,
            l.t("loop0"),
            jumps[1].clone(),
        )]));
    }
    l.l("endloop0");
    for _ in field0..field_num {
        l.i(drf);
    }
    if jumps.is_empty() {
        // jumps to end
        l.i(MinInfBInstrSV::new([(drf, (l.t("end"), 0, 2))]));
    } else {
        // jumps to jumps[0]
        l.i(MinInfBInstrSV::new([(drf, jumps[0].clone())]));
    }
    l.switch(2);
    l.l("end");
}

// input_state_num = 1, output_state_num = 2
pub fn inc_fast_pack<IntoRel>(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    field_num: usize,
    field0: usize,
    jumps: &[IntoRel],
) where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
{
    xxc_fast_pack(b, true, tb, field_num, field0, jumps);
}

fn int_apply_table<IntoRel2>(
    l: &mut LocalLabels<MIStdSVHBuilder, String>,
    prev_table: &mut Option<(&[usize], usize)>,
    label_count: &mut usize,
    func: MinInfFunc,
    breaks: &[IntoRel2],
    break_count: &mut usize,
) where
    IntoRel2: Clone,
    MinInfRelSV<String>: From<(String, usize, usize)>,
    MinInfRelSV<String>: From<IntoRel2>,
{
    if let Some((prev_table, next_state_num)) = prev_table.take() {
        let label = format!("lbl{}", *label_count);
        l.i(MinInfBInstrSV::new(prev_table.chunks(2).map(|x| {
            (
                func,
                if x[0] < 2 * next_state_num {
                    MinInfRelSV::<String>::from((l.t(&label), x[0] >> 1, next_state_num))
                } else {
                    let i = *break_count;
                    *break_count += 1;
                    MinInfRelSV::<String>::from(breaks[i].clone())
                },
                if x[1] < 2 * next_state_num {
                    MinInfRelSV::<String>::from((l.t(&label), x[1] >> 1, next_state_num))
                } else {
                    let i = *break_count;
                    *break_count += 1;
                    MinInfRelSV::<String>::from(breaks[i].clone())
                },
            )
        })));
        l.switch(next_state_num);
        l.l(label);
        *label_count += 1;
    } else {
        l.i(func);
    }
}

/// Process fields.
/// revdir - if true then process in reverse (data position must be at end).
/// initial_state_num - number of initial states
/// fields - fields to process in form
/// (field_number, next_state_num, to_write, transform_table)
/// table - table of transforms. Index is in form [field_value, previous_state].
/// Value in form: [new_field_value, next_state] - first bit is field value.
/// if new_field in table is next_state_num then break calculation jump to break
/// jumps - list of jumps. if empty then jump to next instruction. Otherwise
/// jump to particular jump. Jump in form: (label, var_state).
/// Start and state_num.
// input_state_num = initial_state_num, output_state_num = initial_state_num
fn process_fields_int<'a, IntoRel>(
    b: &'a mut MIStdSVHBuilder,
    tb: bool,
    revdir: bool,
    field_num: usize,
    initial_state_num: usize,
    fields: &[(usize, usize, bool, &[usize])],
    breaks: &[IntoRel],
    pack_finish: bool,
) -> LocalLabels<'a, MIStdSVHBuilder, String>
where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
    MinInfRelSV<String>: From<(String, usize, usize)>,
{
    let mut l = anon_local_labels(b);
    let drf = minf_drf(tb);
    let db = minf_db(tb);
    let dr = minf_dr(tb);
    let (drw0, drw1) = (minf_drw0(tb), minf_drw1(tb));
    // check field table length.
    {
        let mut state_num = initial_state_num;
        for field in fields {
            assert_eq!(field.3.len(), 2 * state_num);
            state_num = field.1;
        }
    }
    {
        // check whether no duplicates
        let mut field_fnos = fields.iter().map(|x| x.0).collect::<Vec<_>>();
        field_fnos.sort();
        field_fnos.dedup();
        assert_eq!(field_fnos.len(), fields.len());
    }
    // check fields data: field number and entries of table
    assert!(
        fields
            .iter()
            .all(|x| x.0 < field_num && x.3.iter().all(|y| *y < 2 * x.1 + 2))
    );
    assert_eq!(initial_state_num, fields.last().unwrap().1);
    // main routine
    let mut fno = if revdir { field_num } else { 0 };
    l.switch(initial_state_num);
    let mut label_count = 0;
    let mut break_count = 0;
    l.l("loop0");
    let next_field_fnos = fields
        .iter()
        .skip(1)
        .map(|x| x.0)
        .chain(std::iter::once(field_num));
    let mut prev_table = Option::<(&[usize], usize)>::None;
    // main generator
    for ((field_fno, next_state_num, to_write, table), next_field_fno) in
        fields.into_iter().zip(next_field_fnos)
    {
        if fno < *field_fno {
            for _ in fno..*field_fno {
                int_apply_table(
                    &mut l,
                    &mut prev_table,
                    &mut label_count,
                    drf,
                    breaks,
                    &mut break_count,
                );
            }
        } else if fno > *field_fno {
            for _ in *field_fno..fno {
                int_apply_table(
                    &mut l,
                    &mut prev_table,
                    &mut label_count,
                    db,
                    breaks,
                    &mut break_count,
                );
            }
        }
        fno = *field_fno;
        // read field
        if !to_write && *field_fno < next_field_fno {
            int_apply_table(
                &mut l,
                &mut prev_table,
                &mut label_count,
                drf,
                breaks,
                &mut break_count,
            );
            fno += 1;
        } else {
            int_apply_table(
                &mut l,
                &mut prev_table,
                &mut label_count,
                dr,
                breaks,
                &mut break_count,
            );
        }
        // time to apply table
        prev_table = Some((table, *next_state_num));
        if *to_write {
            if let Some((prev_table, next_state_num)) = prev_table.take() {
                let label = format!("lbl{}", label_count);
                l.i(MinInfBInstrSV::new(prev_table.chunks(2).map(|x| {
                    (
                        if (x[0] & 1) != 0 { drw1 } else { drw0 },
                        if (x[1] & 1) != 0 { drw1 } else { drw0 },
                        if x[0] < 2 * next_state_num {
                            MinInfRelSV::<String>::from((l.t(&label), x[0] >> 1, next_state_num))
                        } else {
                            let i = break_count;
                            break_count += 1;
                            MinInfRelSV::<String>::from(breaks[i].clone())
                        },
                        if x[1] < 2 * next_state_num {
                            MinInfRelSV::<String>::from((l.t(&label), x[1] >> 1, next_state_num))
                        } else {
                            let i = break_count;
                            break_count += 1;
                            MinInfRelSV::<String>::from(breaks[i].clone())
                        },
                    )
                })));
                l.switch(next_state_num);
                l.l(label);
                label_count += 1;
            } else {
                panic!("Unexpected no table");
            }
        }
    }
    // finish
    if revdir {
        for _ in 0..fno {
            int_apply_table(
                &mut l,
                &mut prev_table,
                &mut label_count,
                db,
                breaks,
                &mut break_count,
            );
        }
        // go to end of previous bit
        if pack_finish {
            int_apply_table(
                &mut l,
                &mut prev_table,
                &mut label_count,
                db,
                breaks,
                &mut break_count,
            );
            // finish (read end mark) at process_pack
        }
    } else {
        if fno < field_num {
            for _ in fno..field_num {
                int_apply_table(
                    &mut l,
                    &mut prev_table,
                    &mut label_count,
                    drf,
                    breaks,
                    &mut break_count,
                );
            }
        }
        if pack_finish {
            int_apply_table(
                &mut l,
                &mut prev_table,
                &mut label_count,
                drf,
                breaks,
                &mut break_count,
            );
        }
    }
    l
}

/// Process pack.
/// revdir - if true then process in reverse (data position must be at end).
/// initial_state_num - number of initial states
/// fields - fields to process in form
/// (field_number, next_state_num, to_write, transform_table)
/// table - table of transforms. Index is in form [field_value, previous_state].
/// Value in form: [new_field_value, next_state] - first bit is field value.
/// if new_field in table is next_state_num then break calculation jump to break
/// jumps - list of jumps. if empty then jump to next instruction. Otherwise
/// jump to particular jump. Jump in form: (label, var_state).
/// Start and state_num.
// input_state_num = initial_state_num, output_state_num = initial_state_num
pub fn process_pack<IntoRel, IntoRel2>(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    revdir: bool,
    field_num: usize,
    initial_state_num: usize,
    fields: &[(usize, usize, bool, &[usize])],
    jumps: &[IntoRel],
    breaks: &[IntoRel2],
) where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
    IntoRel2: Clone,
    MinInfRelSV<String>: From<IntoRel2>,
{
    let dr = minf_dr(tb);
    if !jumps.is_empty() {
        // check last next_state_num to jumps length
        assert_eq!(jumps.len(), fields.last().unwrap().1);
    }
    let mut l = process_fields_int::<IntoRel2>(
        b,
        tb,
        revdir,
        field_num,
        initial_state_num,
        fields,
        breaks,
        true,
    );
    // end of loop
    if revdir {
        // if read end mark to check end, if start then go to jumps
        if jumps.is_empty() {
            l.i(MinInfBInstrSV::new_func01_many_nc(
                dr,
                l.t("end0"),
                1isize,
                initial_state_num,
            ));
        } else {
            l.i(MinInfBInstrSV::new(
                jumps
                    .into_iter()
                    .map(|rel: &IntoRel| (dr, rel.clone(), 1isize)),
            ));
        }
    }
    if jumps.is_empty() {
        l.i(MinInfBInstrSV::new_func01_many_nc(
            MINF_MR,
            l.t("loop0"),
            l.t("end0"),
            initial_state_num,
        ));
    } else {
        l.i(MinInfBInstrSV::new(jumps.into_iter().map(
            |rel: &IntoRel| (MINF_MR, (l.t("loop0"), initial_state_num), rel.clone()),
        )));
    }
    l.switch(initial_state_num);
    l.l("end0");
}

pub fn to_memaddr_pack(b: &mut MIStdSVHBuilder, field_num: usize, field: usize) {
    let mut l = anon_local_labels(b);
    let drf = MINF_TBRF;
    assert!(field < field_num);
    l.l("loop0");
    for _ in 0..field {
        l.i(drf);
    }
    l.i(drf);
    l.i((MINF_MARW0, MINF_MARW1));
    for _ in field + 1..field_num {
        l.i(drf);
    }
    l.i(drf);
    l.i((MINF_MARF, l.t("loop0"), 1isize));
    l.l("end");
}

pub fn to_memaddr_neg_pack(b: &mut MIStdSVHBuilder, field_num: usize, field: usize) {
    let mut l = anon_local_labels(b);
    let drf = MINF_TBRF;
    assert!(field < field_num);
    l.l("loop0");
    for _ in 0..field {
        l.i(drf);
    }
    l.i(drf);
    l.i((MINF_MARW1, MINF_MARW0));
    for _ in field + 1..field_num {
        l.i(drf);
    }
    l.i(drf);
    l.i((MINF_MARF, l.t("loop0"), 1isize));
    l.l("end");
}

pub fn from_memaddr_pack(b: &mut MIStdSVHBuilder, field_num: usize, field: usize) {
    let mut l = anon_local_labels(b);
    let drf = MINF_TBRF;
    let (drw0, drw1) = (MINF_TBRW0, MINF_TBRW1);
    assert!(field < field_num);
    l.l("loop0");
    for _ in 0..field {
        l.i(drf);
    }
    l.i(MINF_MARF);
    l.i((drw0, drw1));
    for _ in field..field_num {
        l.i(drf);
    }
    l.i(drf);
    l.i((MINF_MR, l.t("loop0"), 1isize));
    l.l("end");
}

// load from memory to pack without mem_address overflowing.
pub fn load_no_pack(
    b: &mut MIStdSVHBuilder,
    revdir: bool,
    mem_revdir: bool,
    field_num: usize,
    field: usize,
) {
    let mut l = anon_local_labels(b);
    let drf = MINF_TBRF;
    let db = MINF_TBB;
    let dr = MINF_TBR;
    let (drw0, drw1) = (MINF_TBRW0, MINF_TBRW1);
    assert!(field < field_num);
    let mut fno = if revdir { field_num } else { 0 };
    l.l("loop0");
    if fno < field {
        for _ in fno..field {
            l.i(drf);
        }
    } else if fno > field {
        for _ in field..fno {
            l.i(db);
        }
    }
    fno = field;
    l.i(MINF_MR);
    l.i((drw0, drw1));
    if revdir {
        for _ in 0..fno {
            l.i(db);
        }
        l.i(db);
        l.i((dr, l.t("end"), 1isize));
    } else {
        for _ in fno..field_num {
            l.i(drf);
        }
        l.i(drf);
    }
    l.i((MINF_MR, 1isize, l.t("end")));
    if mem_revdir {
        dec_mem_address(&mut l.b);
    } else {
        inc_mem_address(&mut l.b);
    }
    l.i((MINF_MR, l.t("loop0")));
    l.l("end");
}

// store data without mem_address overflowing.
pub fn store_no_pack(
    b: &mut MIStdSVHBuilder,
    revdir: bool,
    mem_revdir: bool,
    field_num: usize,
    field: usize,
) {
    let mut l = anon_local_labels(b);
    let drf = MINF_TBRF;
    let db = MINF_TBB;
    let dr = MINF_TBR;
    assert!(field < field_num);
    let mut fno = if revdir { field_num } else { 0 };
    l.l("loop0");
    if fno < field {
        for _ in fno..field {
            l.i(drf);
        }
    } else if fno > field {
        for _ in field..fno {
            l.i(db);
        }
    }
    fno = field;
    if revdir {
        l.i(dr);
    } else {
        l.i(drf);
        fno += 1;
    }
    l.i((MINF_MRW0, MINF_MRW1));
    if revdir {
        for _ in 0..fno {
            l.i(db);
        }
        l.i(db);
        l.i((dr, l.t("end"), 1isize));
    } else {
        for _ in fno..field_num {
            l.i(drf);
        }
        l.i(drf);
    }
    l.i((MINF_MR, 1isize, l.t("end")));
    if mem_revdir {
        dec_mem_address(&mut l.b);
    } else {
        inc_mem_address(&mut l.b);
    }
    l.i((MINF_MR, l.t("loop0"), 1isize));
    l.l("end");
}

// init_state=1 for checking
pub fn ifzero_pack<IntoRel>(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    revdir: bool,
    field_num: usize,
    field0: usize,
    jumps: &[IntoRel],
) where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
{
    process_pack::<IntoRel, &str>(
        b,
        tb,
        revdir,
        field_num,
        2,
        &[(field0, 2, false, &[0b00, 0b00, 0b10, 0b00])],
        jumps,
        &[],
    );
}

pub fn andorxor_2pack(b: &mut MIStdSVHBuilder) {
    let mut l = anon_local_labels(b);
    let drf = MINF_TBRF;
    let dr = MINF_TBR;
    let (drw0, drw1) = (MINF_TBRW0, MINF_TBRW1);
    let erf = MINF_MARF;
    let er = MINF_MAR;
    let eb = MINF_MAB;
    // mem_addr bits:
    // 00 - and, 10 - or, x1 - xor
    l.l("loop0");
    l.i(erf);
    l.i((er, l.t("andor"), l.t("xor")));
    l.l("andor");
    l.i((drf, l.t("and"), l.t("or")));
    l.l("and");
    l.i((drw0, l.t("endop"), 1isize));
    l.l("andx");
    l.i((drw0, drw1, l.t("endop")));
    l.l("or");
    l.i((drw1, l.t("andx"), l.t("endop")));
    l.l("xor");
    l.i(drf);
    l.i((dr, l.t("andx"), 1isize));
    l.i((drw1, drw0));
    l.l("endop");
    l.i(eb);
    l.i(drf);
    l.i(drf);
    l.i((MINF_MR, l.t("loop0"), 1isize));
}

// ADC - add with carry, state is carry
pub fn adc_pack<IntoRel>(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    field_num: usize,
    field0: usize,
    field1: usize,
    jumps: &[IntoRel],
) where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
{
    process_pack::<IntoRel, &str>(
        b,
        tb,
        false,
        field_num,
        2,
        &[
            (field0, 4, false, &[0b000, 0b100, 0b010, 0b110]),
            (
                field1,
                2,
                true,
                &[0b00, 0b01, 0b01, 0b10, 0b01, 0b10, 0b10, 0b11],
            ),
        ],
        jumps,
        &[],
    );
}

// SBC - subtract with carry (A-B-!C), state is carry
pub fn sbc_pack<IntoRel>(
    b: &mut MIStdSVHBuilder,
    tb: bool,
    field_num: usize,
    field0: usize,
    field1: usize,
    jumps: &[IntoRel],
) where
    IntoRel: Clone,
    MinInfRelSV<String>: From<IntoRel>,
{
    process_pack::<IntoRel, &str>(
        b,
        tb,
        false,
        field_num,
        2,
        &[
            (field0, 4, false, &[0b000, 0b100, 0b010, 0b110]),
            (
                field1,
                2,
                true,
                &[0b01, 0b00, 0b10, 0b01, 0b10, 0b01, 0b11, 0b10],
            ),
        ],
        jumps,
        &[],
    );
}

pub fn ror_2pack(b: &mut MIStdSVHBuilder) {
    let mut l = anon_local_labels(b);
    let dr = MINF_TBR;
    let db = MINF_TBB;
    let (drw0, drw1) = (MINF_TBRW0, MINF_TBRW1);
    let er = MINF_MAR;
    let (erw0, erw1) = (MINF_MARW0, MINF_MARW1);
    // memaddr[0] - last bit
    l.l("loop0");
    l.i(db);
    l.i(er);
    l.i((drw0, drw1)); // store to field1
    l.i(db); // to field0
    l.i(dr);
    l.i((erw0, erw1));
    l.i(db); // previous end
    l.i(dr);
    l.i((MINF_MR, l.t("loop0"), 1isize));
}

pub fn ma_tb0_adc_2pack(b: &mut MIStdSVHBuilder) {
    let mut loc = anon_local_labels(b);
    loc.switch(2);
    loc.l("add_loop");
    loc.i(MINF_MARF); // read IMM
    let add_loop_s4 = loc.t("add_loop_s4");
    loc.i(MinInfBInstrSV::new([
        (
            MINF_TBR,
            (&add_loop_s4, 0, 4usize),
            (&add_loop_s4, 2, 4usize),
        ),
        (
            MINF_TBR,
            (&add_loop_s4, 1, 4usize),
            (&add_loop_s4, 3, 4usize),
        ),
    ])); // read PC
    loc.switch(4);
    loc.l("add_loop_s4");
    let add_loop_s2 = loc.t("add_loop_s2");
    loc.i(MinInfBInstrSV::new([
        (
            MINF_TBRW0,
            MINF_TBRW1,
            (&add_loop_s2, 0, 2usize),
            (&add_loop_s2, 0, 2usize),
        ),
        (
            MINF_TBRW1,
            MINF_TBRW0,
            (&add_loop_s2, 0, 2usize),
            (&add_loop_s2, 1, 2usize),
        ),
        (
            MINF_TBRW1,
            MINF_TBRW0,
            (&add_loop_s2, 0, 2usize),
            (&add_loop_s2, 1, 2usize),
        ),
        (
            MINF_TBRW0,
            MINF_TBRW1,
            (&add_loop_s2, 1, 2usize),
            (&add_loop_s2, 1, 2usize),
        ),
    ]));
    loc.switch(2);
    loc.l("add_loop_s2");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i(MinInfBInstrSV::new([
        (
            MINF_MR,
            (loc.t("add_loop"), 0, 2usize),
            (loc.t("add_end"), 0, 1usize),
        ),
        (
            MINF_MR,
            (loc.t("add_loop"), 1, 2usize),
            (loc.t("add_end"), 0, 1usize),
        ),
    ]));
    loc.switch(1);
    loc.l("add_end");
}

// BLABLA CPU:
// N - length of word (must be power of 2).
// Registers: R0 (hidden), R1 (hidden), PC, FLAGS (C,Z)
// FLAGS: bit 0 - carry (C), bit 1 - zero (Z).
//
// Instr format:
// Divide into nibbles (4-bit words):
// opcode,[imm0[,imm1,...]]
// encoding of imm:
// [imm0,imm1,imm2,0][imm3,imm4,imm5,0],....[immn-3,immn-2,immn-1,1]
// immx - x'th bit of immediate value. immediates are unsigned.
//
// Immediate in conditional jumps are relative addresses with sign.
// Sign is first bit of immediate and rest is value of offset.
// If sign=1 then offset is negative: -value-1.
//
// version 3:
// 0: MOV [[imm0]],[[imm1]]
// 1: XOR [imm0],[imm1]
// 2: ADC [imm0],[imm1]
// 3: SBC [imm0],[imm1]
// 4: AND [imm0],[imm1]
// 5: OR [imm0],[imm1]
// 6: MOV [imm0],[imm1]
// 7: MOV [imm1],imm0
// 8: PUSH [imm]; load stack position (current address) to [imm]
// 9: JMP [imm]
// 10: POP [imm]; special case for indirect handling: no load indirect!
// 11: PUSH imm
// 12: BCC imm  # if no carry
// 13: BNE imm  # if not zero
// 14: CALL imm
// 15: LDSP/PUSH/RET/STOP opcode2:
//     0: ROR [imm]
//     1: LDSP [imm]
//     2: WLEN [imm] # store word length to [imm]
//     3: RET
//     4: CLC
//     5: SEC
//     6: STOP
//     7: STOP
//
// Flag C modified by ADC, SBC, ROR, CLC, SEC.
// FLag Z modified by MOV, XOR, ADC, SBC, AND, OR, PUSH, POP, LDSP, WLEN.
//
// Default stack position: (1<<N)-1. Stack move backward.
//
// Internals:
// Initialization:
// In mem_address: [0,....,1] - 1 at (2*log2(N)-1) position in mem_address.
// Previous bits of mem_address are zero.
//
// Pack format: [field0_0,field1_0,...,0,....,field0_n,field1_n,...,1]
// fieldX_Y - Y'th bit of X'th field.
//
// Workspace layout:
// In temp_buffer:
// [stack_space,1,bits_bits,1,flags,1,[R0,R1 pack],[PC,SP pack],
//  opcode,ext_opcode,1]
//
// Hint for ALU operations:
// Load imm0 to R1 and load [imm0] (then imm0 in mem_address) to R1. Swap R0 and R1.
// Load imm1 to R1 and load [imm1] (then imm0 in mem_address) to R1.
// Make operation. Clear lower bits in mem_address. Store result to imm1].
// Important: Do not carry higher bits of mem_address while loading.

pub const INT_STACK_LEN: usize = 4;

pub fn blabla_init(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_init");
    // skip internal stack
    loc.i(MINF_TBRW1);
    for _ in 0..INT_STACK_LEN {
        loc.i(MINF_TBRF);
    }
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    loc.l("loop0");
    loc.i(MINF_TBRW0);
    loc.i(MINF_MARF);
    loc.i(MINF_MARF);
    loc.i((MINF_TBRF, MINF_TBRW1, loc.t("loop0"), 1isize));
    // skip 1 at end of bits_bits
    loc.i(MINF_TBRF);
    // skip flags
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    // move back
    to_start(&mut loc.b, false);
    // generate pack with registers
    let pack_loop_cont = loc.t("pack_loop_cont");
    let pack_loop_end = loc.t("pack_loop_end");
    loc.l("pack_loop");
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBRF);
    inc_fast_pack(
        &mut loc.b,
        false,
        1,
        0,
        &[(pack_loop_cont, 0, 1usize), (pack_loop_end, 0, 1usize)],
    );
    loc.switch(1);
    loc.l("pack_loop_cont");
    to_start(&mut loc.b, false);
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBRF, loc.t("pack_loop")));
    loc.l("pack_loop_end");
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    to_start(&mut loc.b, false);
    // generate next pack with PC and SP.
    let pack_loop2_cont = loc.t("pack_loop2_cont");
    let pack_loop2_end = loc.t("pack_loop2_end");
    loc.l("pack_loop2");
    // PC field
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBRF);
    // SP field (set to ((1<<N)-1))
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    inc_fast_pack(
        &mut loc.b,
        false,
        1,
        0,
        &[(pack_loop2_cont, 0, 1usize), (pack_loop2_end, 0, 1usize)],
    );
    loc.switch(1);
    loc.l("pack_loop2_cont");
    to_start(&mut loc.b, false);
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBRF, loc.t("pack_loop2")));
    loc.l("pack_loop2_end");
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    // skip opcode
    loc.i(MINF_TBRW0); // must be cleared
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0); // must be cleared
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0); // must be cleared
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0); // must be cleared
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0); // must be cleared
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW1);
    //
    loc.i(MINF_MAB);
    loc.i(MINF_MARW0);
    to_start(&mut loc.b, false);
    // go back in temp_buffer
    // go back after end of second pack
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
    //
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
}

pub fn add_blabla_to_pack1(builder: &mut MIStdSVHBuilder, copy: usize) {
    // if routine then number of calls must not be greater than 4 because it uses MA stack.
    let name = if copy != 0 {
        format!("blabla_to_pack1{}", copy)
    } else {
        "blabla_to_pack1".to_string()
    };
    let (fb, ret) = builder.add_routine(&name, false);
    let mut fb = fb.borrow_mut();
    // skip internal stack
    fb.i(MINF_TBRF); // skip 1
    forward_to_one(&mut fb, true);
    fb.i(MINF_TBRF);
    // at start of workspace
    fb.i(MINF_TBRF);
    forward_to_one(&mut fb, true);
    fb.i(MINF_TBRF);
    // skip flags
    fb.i(MINF_TBRF);
    fb.i(MINF_TBRF);
    fb.i((MINF_TBRF, ret));
}

pub fn add_blabla_back_to_stack_top(builder: &mut MIStdSVHBuilder, copy: usize) {
    // if routine then number of calls must not be greater than 4 because it uses MA stack.
    let name = if copy != 0 {
        format!("blabla_back_to_stack_top{}", copy)
    } else {
        "blabla_back_to_stack_top".to_string()
    };
    let (fb, ret) = builder.add_routine(&name, false);
    let mut fb = fb.borrow_mut();
    skip_pack_backward(&mut fb, true, 2, false, true);
    fb.i(MINF_TBB);
    // skip flags
    fb.i(MINF_TBB);
    fb.i(MINF_TBB);
    // skip 1
    fb.i(MINF_TBB);
    back_to_one(&mut fb, true);
    fb.i(MINF_TBB);
    // back_to_one tb
    fb.i(MINF_TBR);
    fb.i((MINF_TBB, MINF_MR, -1isize, ret));
}

pub fn add_blabla_back_to_stack_top_p2(builder: &mut MIStdSVHBuilder, copy: usize) {
    // if routine then number of calls must not be greater than 4 because it uses MA stack.
    let name = if copy != 0 {
        format!("blabla_back_to_stack_top_p2_{}", copy)
    } else {
        "blabla_back_to_stack_top_p2".to_string()
    };
    let (fb, ret) = builder.add_routine(&name, false);
    let mut fb = fb.borrow_mut();
    skip_pack_backward(&mut fb, true, 2, true, true);
    skip_pack_backward(&mut fb, true, 2, true, true);
    fb.i(MINF_TBB);
    // skip flags
    fb.i(MINF_TBB);
    fb.i(MINF_TBB);
    // skip 1
    fb.i(MINF_TBB);
    back_to_one(&mut fb, true);
    fb.i(MINF_TBB);
    // back_to_one tb
    fb.i(MINF_TBR);
    fb.i((MINF_TBB, MINF_MR, -1isize, ret));
}

pub fn add_blabla_back_to_bits_bits(builder: &mut MIStdSVHBuilder) {
    let (fb, ret) = builder.add_routine("blabla_back_to_bits_bits", false);
    let mut fb = fb.borrow_mut();
    skip_pack_backward(&mut fb, true, 2, true, true);
    skip_pack_backward(&mut fb, true, 2, true, true);
    fb.i(MINF_TBB);
    fb.i(MINF_TBB);
    fb.i(MINF_TBB);
    fb.i(MINF_TBB);
    back_to_one(&mut fb, true);
    fb.i((MINF_TBRF, ret));
}

pub fn add_blabla_back_to_flags_end(builder: &mut MIStdSVHBuilder) {
    let (fb, ret) = builder.add_routine("blabla_back_to_flags_end", false);
    let mut fb = fb.borrow_mut();
    skip_pack_backward(&mut fb, true, 2, true, true);
    skip_pack_backward(&mut fb, true, 2, true, true);
    fb.i((MINF_TBB, ret));
}

pub fn add_blabla_push_part(builder: &mut MIStdSVHBuilder) {
    let (fb, ret) = builder.add_routine("blabla_push_part", false);
    let mut fb = fb.borrow_mut();
    fb.i(MINF_TBRF);
    fb.i(MINF_TBRF);
    fb.i(MINF_TBRF);
    skip_pack_forward(&mut fb, true, 2, false, false);
    fb.i(MinInfBInstrSV::new_01_rsv(
        MINF_MR,
        (next_start(), 1, 2usize),
    ));
    blabla_sp_to_ma_dec(&mut fb);
    skip_pack_backward_with_sec_pack(&mut fb, true, 2, false, false);
    fb.i((MINF_MR, ret));
}

pub fn add_blabla_pop_part(builder: &mut MIStdSVHBuilder) {
    let (fb, ret) = builder.add_routine("blabla_pop_part", false);
    let mut fb = fb.borrow_mut();
    fb.i(MINF_TBRF);
    fb.i(MINF_TBRF);
    fb.i(MINF_TBRF);
    skip_pack_forward(&mut fb, true, 2, false, false);
    fb.i(MinInfBInstrSV::new_01_rsv(
        MINF_MR,
        (next_start(), 1, 2usize),
    ));
    blabla_sp_inc_to_ma(&mut fb);
    skip_pack_backward_with_sec_pack(&mut fb, true, 2, false, true);
    fb.i((MINF_MR, ret));
}

// copy PC to mem_address
pub fn blabla_pc_to_ma(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_pc_to_ma");
    loc.l("start");
    loc.b.call_01("blabla_to_pack1", MINF_MR);
    // skip R0,R1 pack
    skip_pack_forward(&mut loc.b, true, 2, false, false);
    loc.i(MINF_MARF);
    loc.i(MINF_MARF);
    loc.l("l3");
    to_memaddr_pack(&mut loc.b, 2, 0);
    to_start(&mut loc.b, false);
}

pub fn blabla_load_opcode(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_load_opcode");
    // after end of workspace
    loc.l("start");
    loc.i(MINF_TBRW1);
    // load first 4-bit word with checking whether is 15
    loc.l("loop0");
    loc.i(MINF_MR);
    loc.i((MINF_TBRW0, MINF_TBRW1, loc.t("set0"), 1isize));
    loc.i((MINF_MR, loc.t("set0"), loc.t("set1")));
    loc.l("set0");
    loc.i(MINF_TBRF);
    loc.i((MINF_TBRW0, loc.t("setend")));
    loc.l("set1");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW1);
    loc.l("setend");
    inc_mem_address(&mut loc.b);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("loop0"), 1isize));
    loc.l("loop0end");
    // at last bit
    loc.i(MINF_TBR);
    // finish if not extended opcode
    loc.i((MINF_MR, MINF_TBRW1, loc.t("endload"), 1isize));
    loc.i(MINF_TBB);
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBB);
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBB);
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBB);
    loc.i(MINF_TBRW0);
    loc.l("loop1");
    loc.i(MINF_MR);
    loc.i((MINF_TBRW0, MINF_TBRW1));
    inc_mem_address(&mut loc.b);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBR);
    loc.i((MINF_MR, loc.t("loop1"), 1isize));
    loc.l("endload");
}

pub fn add_blabla_swap_pack(builder: &mut MIStdSVHBuilder) {
    // if routine then number of calls must not be greater than 2 because it uses MA stack.
    builder.add_routine_local("blabla_swap_pack", false, |mut loc, ret| {
        loc.l("start");
        rotl_fields_pack(&mut loc.b, true, 2);
        skip_pack_backward(&mut loc.b, true, 2, false, false);
        loc.i((MINF_MR, ret));
        loc.l("end");
    });
}

pub fn add_blabla_load_arg(builder: &mut MIStdSVHBuilder) {
    builder.add_routine_local("blabla_load_arg", true, |mut loc, ret| {
        loc.l("start");
        // set new stack top
        loc.i(MINF_TBRW1);
        loc.i(MINF_TBRF);
        loc.b.call_01("blabla_to_pack1", MINF_MR);
        loc.b.call_01("blabla_swap_pack", MINF_MR);
        // at R0,R1,pack
        loc.l("loop0");
        loc.i(MINF_TBRF);
        loc.i(MINF_MR);
        loc.i((MINF_TBRW0, MINF_TBRW1));
        loc.i(MINF_TBRF);
        loc.i(MINF_TBRF);
        // if end of pack1 then FAIL
        loc.l("fail");
        loc.i((MINF_MR, MINF_STOP));
        loc.l("skip_endmark");
        inc_mem_address(&mut loc.b);
        loc.l("check_imm_end");
        // check if xxx11 bit - then of arg
        loc.i(MINF_MARF);
        loc.i((MINF_MAB, MINF_MAR, loc.t("loop0"), 1isize));
        loc.i((MINF_MAB, MINF_MR, loc.t("loop0"), 1isize));
        loc.i((MINF_MAB, loc.t("skip_endmark"), 1isize));
        loc.l("loop0end");
        inc_mem_address(&mut loc.b); // to end
        loc.l("skip_clr_loop");
        loc.i(MINF_TBRF);
        loc.i(MINF_TBRW0);
        loc.i(MINF_TBRF);
        loc.i(MINF_TBRF);
        loc.i((MINF_MR, loc.t("skip_clr_loop"), 1isize));
        loc.b.call_01("blabla_back_to_stack_top", MINF_MR);
        // reset stack top
        // IMPORTANT: Set if needed (for example if needed to back to stack top).
        loc.i((MINF_TBRW0, ret));
        loc.l("end");
    });
}

pub fn blabla_load_instr_args(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_load_instr_args");
    loc.l("start");
    // at after opcode
    // loc.i(MINF_TBB);
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_f"), loc.t("opc_10_1f")));
    loc.l("opc_0_f");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_7"), loc.t("opc_8_f")));
    loc.l("opc_0_7");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_3"), loc.t("opc_4_7")));
    loc.l("opc_0_3");
    loc.i((MINF_TBB, loc.t("two_args_bit_back")));
    loc.l("opc_4_7");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("two_args_bit_back"), loc.t("opc_6_7")));
    loc.l("opc_6_7");
    loc.i((MINF_MR, loc.t("two_args_bit_back")));
    loc.l("opc_8_f");
    loc.i(MINF_TBB);
    loc.i((MINF_TBB, loc.t("one_arg_bit_back")));
    loc.l("opc_10_1f");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, MINF_STOP, loc.t("opc_10_17"), 1isize));
    loc.l("opc_10_17");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, MINF_TBB, loc.t("opc_10_13"), loc.t("opc_14_17")));
    loc.l("opc_10_13");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("one_arg_bit_back"), loc.t("opc_12_13")));
    loc.l("opc_12_13");
    loc.i(MINF_TBR);
    loc.i((
        MINF_MR,
        loc.t("one_arg_bit_back"),
        loc.t("zero_args_bit_back"),
    ));
    loc.l("opc_14_17");
    loc.i((MINF_TBB, loc.t("zero_args_bit_back")));
    //
    loc.l("two_args_bit_back");
    loc.b.call_01("blabla_back_to_stack_top_p2", MINF_TBB);
    loc.i((MINF_MR, loc.t("two_args")));
    loc.l("one_arg_bit_back");
    loc.b.call_01("blabla_back_to_stack_top_p2", MINF_TBB);
    loc.i((MINF_MR, loc.t("one_arg")));
    loc.l("zero_args_bit_back");
    loc.b.call_01("blabla_back_to_stack_top_p2", MINF_TBB);
    loc.i((MINF_MR, loc.t("zero_args")));
    //
    loc.l("two_args");
    loc.b.call_01("blabla_load_arg", MINF_MR);
    loc.l("one_arg");
    loc.b.call_01("blabla_load_arg", MINF_MR);
    loc.l("zero_args");
    loc.i(MINF_TBRW1); // set stack top
    loc.l("end");
}

pub fn blabla_ma_to_pc(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_ma_to_pc");
    loc.l("start");
    loc.b.call_01("blabla_to_pack1", MINF_MR);
    skip_pack_forward(&mut loc.b, true, 2, false, false);
    loc.i(MINF_MARF);
    loc.i(MINF_MARF);
    loc.l("to_ma");
    from_memaddr_pack(&mut loc.b, 2, 0);
    skip_pack_backward(&mut loc.b, true, 2, false, false);
    loc.l("clear_after");
    // clear bit after memaddr
    loc.i(MINF_MARW0);
    // to_start: if non-zero in pc in ma then failure
    loc.i((MINF_MAB, MINF_STOP));
    loc.i((MINF_MAB, 1isize, 0isize)); // go to start of mem_address
    loc.l("end");
}

pub fn add_blabla_load_indirect(builder: &mut MIStdSVHBuilder) {
    builder.add_routine_local("blabla_load_indirect", true, |mut loc, ret| {
        loc.l("start");
        // set new stack top
        loc.i(MINF_TBRW1);
        loc.i(MINF_TBRF);
        // skip internal stack
        loc.i(MINF_TBRF); // skip 1
        forward_to_one(&mut loc.b, true);
        loc.i(MINF_TBRF);
        // clear mem_address lower bits_bits bits
        loc.l("mamloop");
        loc.i(MINF_MARW0);
        loc.i(MINF_TBRF);
        loc.i((MINF_MARF, loc.t("mamloop"), 1isize));
        loc.l("mamloopend");
        // skip flags
        loc.i(MINF_TBRF);
        loc.i(MINF_TBRF);
        loc.i(MINF_TBRF);
        // copy to memaddr
        to_memaddr_pack(&mut loc.b, 2, 1);
        loc.l("l1");
        to_start(&mut loc.b, false);
        loc.l("l2");
        skip_pack_backward(&mut loc.b, true, 2, false, false);
        // load value from memory
        loc.l("l3");
        // to swap
        loc.b.call_01("blabla_swap_pack", MINF_MR);
        loc.l("l4");
        load_no_pack(&mut loc.b, false, false, 2, 0);
        //
        loc.b.call_01("blabla_back_to_stack_top", MINF_MR);
        // reset stack top
        // IMPORTANT: Set if needed (for example if needed to back to stack top).
        loc.i((MINF_TBRW0, ret));
        loc.l("end");
    });
}

pub fn blabla_sp_to_ma_dec(builder: &mut MIStdSVHBuilder) {
    let mut loc = anon_local_labels(builder);
    loc.switch(2);
    loc.l("loop0");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBR);
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.i(MINF_TBR);
    loc.i(MinInfBInstrSV::new([
        (
            MINF_TBRW0,
            MINF_TBRW1,
            (1isize, 0, 2usize),
            (1isize, 0, 2usize),
        ),
        (
            MINF_TBRW1,
            MINF_TBRW0,
            (1isize, 1, 2usize),
            (1isize, 0, 2usize),
        ),
    ]));
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    let end = loc.t("end");
    let loop0 = loc.t("loop0");
    loc.i(MinInfBInstrSV::new([
        (MINF_MARF, (&loop0, 0, 2usize), (&end, 0, 1usize)),
        (MINF_MARF, (&loop0, 1, 2usize), (&end, 0, 1usize)),
    ]));
    loc.switch(1);
    loc.l("end");
}

pub fn blabla_sp_inc_to_ma(builder: &mut MIStdSVHBuilder) {
    let mut loc = anon_local_labels(builder);
    loc.switch(2);
    loc.l("loop0");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBR);
    loc.i(MinInfBInstrSV::new([
        (
            MINF_TBRW0,
            MINF_TBRW1,
            (1isize, 0, 2usize),
            (1isize, 0, 2usize),
        ),
        (
            MINF_TBRW1,
            MINF_TBRW0,
            (1isize, 0, 2usize),
            (1isize, 1, 2usize),
        ),
    ]));
    loc.i(MINF_TBR);
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    let end = loc.t("end");
    let loop0 = loc.t("loop0");
    loc.i(MinInfBInstrSV::new([
        (MINF_MARF, (&loop0, 0, 2usize), (&end, 0, 1usize)),
        (MINF_MARF, (&loop0, 1, 2usize), (&end, 0, 1usize)),
    ]));
    loc.switch(1);
    loc.l("end");
}

pub fn blabla_load_instr_indirects(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_load_instr_indirects");
    loc.l("start");
    // loc.i(MINF_TBB);
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_f"), loc.t("opc_10_1f")));
    loc.l("opc_0_f");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_7"), loc.t("opc_8_f")));
    loc.l("opc_0_7");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_3"), loc.t("opc_4_7")));
    loc.l("opc_0_3");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_0_1"), loc.t("two_args_back")));
    loc.l("opc_0_1");
    loc.i(MINF_TBR);
    loc.i((
        MINF_TBB,
        MINF_MR,
        loc.t("two_args_twice_back"),
        loc.t("two_args_back"),
    ));
    loc.l("opc_4_7");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("two_args_back"), loc.t("opc_6_7")));
    loc.l("opc_6_7");
    loc.i(MINF_TBR);
    loc.i((MINF_MR, loc.t("two_args_back"), loc.t("one_arg_back")));
    loc.l("opc_8_f");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_8_b"), loc.t("opc_c_f")));
    loc.l("opc_8_b");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("one_arg_back"), loc.t("zero_args_back")));
    loc.l("opc_c_f");
    loc.i((MINF_TBB, loc.t("zero_args_back")));
    loc.l("opc_10_1f");
    loc.i(MINF_TBB);
    loc.l("opc_10_17");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("opc_10_13"), loc.t("opc_14_17")));
    loc.l("opc_10_13");
    loc.i(MINF_TBR);
    loc.i((MINF_TBB, loc.t("one_arg_back"), loc.t("opc_12_13")));
    loc.l("opc_12_13");
    loc.i(MINF_TBR);
    loc.i((MINF_MR, loc.t("one_arg_back"), loc.t("zero_args_back")));
    loc.l("opc_14_17");
    loc.i((MINF_TBB, loc.t("zero_args_back")));
    // at after opcode
    loc.l("two_args_twice_back");
    loc.b.call_01("blabla_back_to_stack_top_p2_1", MINF_MR);
    loc.i((MINF_MR, loc.t("two_args_twice")));
    loc.l("two_args_back");
    loc.b.call_01("blabla_back_to_stack_top_p2_1", MINF_TBB);
    loc.i((MINF_MR, loc.t("two_args")));
    loc.l("one_arg_back");
    loc.b.call_01("blabla_back_to_stack_top_p2_1", MINF_TBB);
    loc.i((MINF_MR, loc.t("one_arg")));
    loc.l("zero_args_back");
    loc.b.call_01("blabla_back_to_stack_top_p2_1", MINF_TBB);
    loc.i((MINF_MR, loc.t("zero_args")));
    //
    loc.l("two_args_twice");
    loc.b.call_01("blabla_load_indirect", MINF_MR);
    loc.b.call_01("blabla_load_indirect", MINF_MR);
    loc.l("two_args");
    loc.b.call_01("blabla_load_indirect", MINF_MR);
    loc.l("one_arg");
    loc.b.call_01("blabla_load_indirect", MINF_MR);
    loc.l("zero_args");
    loc.i(MINF_TBRW1); // set stack top
    loc.l("end");
}

pub fn blabla_execute_instr(builder: &mut MIStdSVHBuilder) {
    let mut loc = LocalLabels::new(builder, "blabla_execute_instr");
    loc.l("start");
    // if MOV [[imm]],[[imm]] then mem_address=[arg0], R1=[[arg1]]
    // if 2-argument instruction then mem_address=arg0, R1=[arg1]
    // if 1-argument instruction then mem_address=arg0, R0=[arg0]
    // if MOV [imm1],imm0 then mem_address=arg1, R0=[arg1], R1=arg0
    // change Z flag
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_0_f"), loc.t("opc_10_1f")));
    loc.l("opc_0_f");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_0_7"), loc.t("opc_8_f")));
    loc.l("opc_0_7");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_0_3"), loc.t("opc_4_7")));
    loc.l("opc_0_3");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_0_1"), loc.t("opc_2_3_adcsbc")));
    loc.l("opc_0_1");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_0_movind"), loc.t("opc_1_xor")));
    //
    // opcode: 0: MOV [[imm]], [[imm]]
    loc.l("opc_0_movind");
    loc.b.call_01("blabla_back_to_stack_top_p2", MINF_MR);
    loc.i(MINF_TBRF);
    forward_to_one(&mut loc.b, true);
    loc.i((MINF_TBRF, loc.t("store")));
    //
    // opcode: 1: XOR [imm], [imm]
    loc.l("opc_1_xor");
    // set xor in MA
    loc.i(MINF_MARW1);
    //
    loc.l("and_or_xor");
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    skip_pack_backward(&mut loc.b, true, 2, true, false);
    andorxor_2pack(&mut loc.b);
    loc.i((MINF_MR, loc.t("before_store_1p")));
    //
    // opcode: 2 ADC [imm], [imm]
    // opcode: 3 SBC [imm], [imm]
    loc.l("opc_2_3_adcsbc");
    loc.i(MINF_TBRW0);
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.i(MINF_MARF);
    loc.i(MINF_TBB);
    loc.l("adcsbc_skip_back");
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    loc.l("adcsbc_skip_to_carry");
    loc.i(MINF_TBB);
    loc.i(MINF_TBB); // to carry flag
    loc.i(MINF_TBRF);
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.l("adcsbc_skip_to_opcode");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i(MINF_MAB); // to opcode
    loc.l("adcsbc_opcode");
    loc.i(MINF_MARF);
    loc.i((MINF_MAR, loc.t("do_adc"), loc.t("do_sbc")));
    loc.l("do_adc");
    let adc_start = next_start();
    loc.i(MinInfBInstrSV::new([(
        MINF_MR,
        (&adc_start, 0usize, 2usize),
        (&adc_start, 1usize, 2usize),
    )]));
    loc.switch(2);
    adc_pack::<&str>(&mut loc.b, true, 2, 0, 1, &[]);
    loc.l("do_adcsbc_cset");
    loc.i(MinInfBInstrSV::new([
        (MINF_MARW0, (loc.t("do_adcsbc_end"), 0usize, 1usize)),
        (MINF_MARW1, (loc.t("do_adcsbc_end"), 0usize, 1usize)),
    ]));
    loc.switch(1);
    loc.l("do_adcsbc_end");
    skip_pack_backward(&mut loc.b, true, 2, false, true);
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_MARW0);
    // set carry flag
    loc.i((MINF_TBRW0, MINF_TBRW1));
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    // skip bits_bits
    back_to_one(&mut loc.b, true);
    loc.i(MINF_MAB);
    loc.i((MINF_TBRF, loc.t("store")));
    //
    loc.l("do_sbc");
    let sbc_start = next_start();
    loc.i(MinInfBInstrSV::new([(
        MINF_MR,
        (&sbc_start, 0usize, 2usize),
        (&sbc_start, 1usize, 2usize),
    )]));
    loc.switch(2);
    let do_adcsbc_cset = loc.t("do_adcsbc_cset");
    sbc_pack(
        &mut loc.b,
        true,
        2,
        0,
        1,
        &[
            (&do_adcsbc_cset, 0usize, 2usize),
            (&do_adcsbc_cset, 1usize, 2usize),
        ],
    );
    loc.switch(1);
    loc.l("opc_4_7");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_4_5_andor"), loc.t("opc_6_7_mov")));
    //
    // opcode 4: AND [imm], [imm]
    // opcode 5: AND [imm], [imm]
    loc.l("opc_4_5_andor");
    loc.i(MINF_MARW0);
    loc.i(MINF_MARF);
    loc.i(MINF_TBRW0);
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.i(MINF_MAB);
    loc.i((MINF_TBB, loc.t("and_or_xor")));
    //
    // opcode 6: MOV [imm], [imm]
    // opcode 7: MOV [imm], imm
    loc.l("opc_6_7_mov");
    loc.i(MINF_TBRW0);
    // opc_0_movind because mov [imm0],imm1 is same except indirect addressing
    loc.i((MINF_TBB, loc.t("opc_0_movind")));
    loc.l("opc_8_f");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_8_b"), loc.t("opc_c_f")));
    loc.l("opc_8_b");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_8_9"), loc.t("opc_a_b")));
    loc.l("opc_8_9");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_8_push"), loc.t("opc_9_jmp")));
    //
    // opcode 8: PUSH [imm]
    loc.l("opc_8_push");
    //
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    copy_pack(&mut loc.b, true, true, 2, 0, 1);
    loc.i((MINF_TBB, loc.t("push_l1")));
    //
    // opcode 9: JMP [imm]
    loc.l("opc_9_jmp");
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    skip_pack_backward(&mut loc.b, true, 2, true, false);
    loc.l("jmp_to_memaddr");
    to_memaddr_pack(&mut loc.b, 2, 0);
    to_start(&mut loc.b, false);
    loc.l("jmp_from_memaddr");
    from_memaddr_pack(&mut loc.b, 2, 0);
    to_start(&mut loc.b, false);
    loc.l("jmp_back");
    skip_pack_backward(&mut loc.b, true, 2, false, true);
    skip_pack_backward(&mut loc.b, true, 2, true, false);
    loc.i((MINF_MR, loc.t("clr_memaddr_loop")));
    //
    loc.l("opc_a_b");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_a_pop"), loc.t("opc_b_push")));
    //
    // opcode 10: POP [imm]
    loc.l("opc_a_pop");
    //
    loc.b.call_01("blabla_back_to_bits_bits", MINF_MR);
    // clear mem_address lower bits_bits bits
    loc.l("pop_mamloop");
    loc.i(MINF_MARW0);
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, loc.t("pop_mamloop"), 1isize));
    loc.l("pop_mamloopend");
    loc.b.call_01("blabla_pop_part", MINF_MAB);
    to_start(&mut loc.b, false);
    skip_pack_backward(&mut loc.b, true, 2, true, false);
    loc.l("pop_l5");
    load_no_pack(&mut loc.b, false, false, 2, 0);
    skip_pack_forward(&mut loc.b, true, 2, false, false);
    // generate opcode=7 MOV [imm1],imm0 - call this instruction to finish POP [imm]
    loc.l("pop_l6");
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW1);
    loc.i(MINF_TBRF);
    loc.i((MINF_TBRF, "blabla_load_instr_indirects:start"));
    //
    // opcode 11: PUSH imm
    loc.l("opc_b_push");
    //
    loc.b.call_01("blabla_back_to_flags_end", MINF_MR);
    loc.l("push_l1");
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.l("push_l2");
    back_to_one(&mut loc.b, true);
    loc.i(MINF_TBRF);
    // clear mem_address lower bits_bits bits
    loc.l("push_mamloop");
    loc.i(MINF_MARW0);
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, loc.t("push_mamloop"), 1isize));
    loc.l("push_mamloopend");
    loc.b.call_01("blabla_push_part", MINF_MAB);
    to_start(&mut loc.b, false); // unnecessary
    skip_pack_forward(&mut loc.b, true, 2, false, true);
    loc.i((MINF_MR, loc.t("opc_0_movind")));
    //
    loc.l("opc_c_f");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_c_d_bccbne"), loc.t("opc_e_call")));
    loc.l("opc_c_d_bccbne");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_c_bcc"), loc.t("opc_d_bne")));
    //
    // opcode 12: BCC relimm
    loc.l("opc_c_bcc");
    loc.b.call_01("blabla_back_to_flags_end", MINF_MR);
    loc.i(MINF_TBB);
    loc.i(MINF_TBR);
    loc.i((MINF_TBRF, MINF_MR, 1isize, loc.t("endx2")));
    loc.l("bcc_chpc");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    // in R0,R1 pack
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    // read first bit
    loc.i((MINF_TBRF, loc.t("bcc_noneg"), loc.t("bcc_neg")));
    // copy all to memaddr
    loc.l("bcc_noneg");
    to_memaddr_pack(&mut loc.b, 2, 1);
    loc.i((MINF_MARW0, loc.t("bcc_l1")));
    loc.l("bcc_neg");
    to_memaddr_neg_pack(&mut loc.b, 2, 1);
    loc.i(MINF_MARW1);
    loc.l("bcc_l1");
    to_start(&mut loc.b, false);
    //
    loc.i(MinInfBInstrSV::new_01_rsv(
        MINF_MR,
        (next_start(), 0, 2usize),
    ));
    ma_tb0_adc_2pack(&mut loc.b);
    // move to start memaddr
    to_start(&mut loc.b, false);
    loc.i((MINF_MR, loc.t("jmp_back")));
    //
    // opcode 13: BNE relimm
    loc.l("opc_d_bne");
    loc.b.call_01("blabla_back_to_flags_end", MINF_MR);
    loc.i(MINF_TBR);
    loc.i((MINF_MR, MINF_TBB, loc.t("bcc_chpc"), loc.t("endx2")));
    //
    // opcode 14: CALL imm
    loc.l("opc_e_call");
    //
    loc.i(MINF_TBB);
    loc.b.call_01("blabla_back_to_bits_bits", MINF_MR);
    // clear mem_address lower bits_bits bits
    loc.l("call_mamloop");
    loc.i(MINF_MARW0);
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, loc.t("call_mamloop"), 1isize));
    loc.l("call_mamloopend");
    loc.b.call_01("blabla_push_part", MINF_MAB);
    to_start(&mut loc.b, false);
    loc.l("call_l5");
    store_no_pack(&mut loc.b, false, false, 2, 0);
    loc.l("call_l6");
    skip_pack_backward(&mut loc.b, true, 2, false, true);
    skip_pack_backward(&mut loc.b, true, 2, true, false);
    loc.l("call_l7");
    to_memaddr_pack(&mut loc.b, 2, 1);
    to_start(&mut loc.b, false);
    loc.l("call_l8");
    from_memaddr_pack(&mut loc.b, 2, 0);
    to_start(&mut loc.b, false);
    loc.i((MINF_MR, loc.t("jmp_back")));
    //
    loc.l("opc_10_1f");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_10_17")));
    loc.l("opc_10_17");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_10_13"), loc.t("opc_14_17")));
    loc.l("opc_10_13");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_10_11"), loc.t("opc_12_13")));
    loc.l("opc_10_11");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_10_ror"), loc.t("opc_11_ldsp")));
    //
    // opcode 16: ROR [imm]
    loc.l("opc_10_ror");
    loc.b.call_01("blabla_back_to_flags_end", MINF_MR);
    loc.i(MINF_TBB);
    loc.l("ror_carry0");
    loc.i(MINF_TBRF);
    // store carry
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.i(MINF_TBRF);
    skip_pack_forward(&mut loc.b, true, 2, true, true);
    loc.l("ror_start");
    ror_2pack(&mut loc.b);
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_MAR);
    loc.l("ror_carry_back");
    // store carry
    loc.i((MINF_TBRW0, MINF_TBRW1));
    loc.i(MINF_TBB);
    loc.l("ror_at_bits_bits");
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
    loc.i((MINF_TBRF, loc.t("store")));
    //
    // opcode 17: LDSP [imm]
    loc.l("opc_11_ldsp");
    //
    loc.l("ldsp_back_and_move_loop");
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_MARF);
    loc.i(MINF_TBB);
    loc.i(MINF_TBR);
    loc.i((
        MINF_MARF,
        MINF_TBRF,
        loc.t("ldsp_back_and_move_loop"),
        1isize,
    ));
    loc.l("ldsp_l1");
    to_memaddr_pack(&mut loc.b, 2, 1);
    loc.i(MINF_MAB);
    loc.l("ldsp_l2");
    // to end of R0,R1 pack
    skip_pack_backward(&mut loc.b, true, 2, false, true);
    loc.l("ldsp_from_ma_loop");
    loc.i(MINF_TBB);
    loc.i(MINF_MARW0);
    loc.i((MINF_TBRW0, MINF_TBRW1));
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_TBR);
    loc.i((MINF_MAB, MINF_TBRF, loc.t("ldsp_from_ma_loop"), 1isize));
    loc.l("ldsp_l3");
    to_start(&mut loc.b, false);
    skip_pack_forward(&mut loc.b, true, 2, false, false);
    loc.i((MINF_MR, loc.t("before_store_1p")));
    //
    loc.l("opc_12_13");
    loc.i(MINF_TBRW0);
    loc.i((MINF_TBB, loc.t("opc_12_wlen"), loc.t("opc_13_ret")));
    //
    // opcode 18: WLEN [imm]
    loc.l("opc_12_wlen");
    //
    loc.b.call_01("blabla_back_to_bits_bits", MINF_MR);
    loc.l("wlen_bb_loop");
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, MINF_MR, loc.t("wlen_bb_loop"), 1isize));
    loc.l("wlen_l2");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.l("wlen_main_loop");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0);
    loc.i(MINF_TBRF);
    loc.i(MINF_MAB);
    loc.i((MINF_TBRF, 1isize, loc.t("wlen_main_loop")));
    loc.l("wlen_l3");
    loc.i(MINF_TBRF);
    loc.i((MINF_TBRW1, loc.t("wlen_main2_cont")));
    loc.l("wlen_main2_loop");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRW0);
    loc.l("wlen_main2_cont");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i((MINF_MR, loc.t("wlen_main2_loop"), loc.t("before_store_1p")));
    //
    // opcode 19: RET
    loc.l("opc_13_ret");
    //
    loc.b.call_01("blabla_back_to_bits_bits", MINF_MR);
    // clear mem_address lower bits_bits bits
    loc.l("ret_mamloop");
    loc.i(MINF_MARW0);
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, loc.t("ret_mamloop"), 1isize));
    loc.l("ret_mamloopend");
    loc.b.call_01("blabla_pop_part", MINF_MAB);
    to_start(&mut loc.b, false);
    loc.i(MINF_TBRF);
    loc.l("ret_l5");
    load_no_pack(&mut loc.b, false, false, 2, 0);
    loc.i((MINF_MR, loc.t("jmp_back")));
    //
    loc.l("opc_14_17");
    loc.i(MINF_TBRW0);
    // 0x16 and 0x17 are STOP.
    loc.b.l("stop");
    loc.i((MINF_TBB, MINF_STOP, loc.t("opc_14_15_clc_sec"), 1isize));
    //
    // opcode 20: CLC
    // opcode 21: SEC
    loc.l("opc_14_15_clc_sec");
    loc.i(MINF_TBRW0);
    loc.i((MINF_MARW0, MINF_MARW1));
    loc.i(MINF_TBB);
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    skip_pack_backward(&mut loc.b, true, 2, true, true);
    loc.l("clcsec_l1");
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    loc.i(MINF_MARW0);
    loc.i((MINF_TBRW0, MINF_TBRW1, loc.t("endx2")));
    //
    // End of instructions. Process MOV and ALU instructions.
    //
    loc.l("before_store_1p");
    loc.b.call_01("blabla_back_to_stack_top", MINF_MR);
    loc.i(MINF_TBRF);
    forward_to_one(&mut loc.b, true);
    loc.i(MINF_TBRF);
    loc.l("store");
    // clear mem_address lower bits_bits bits
    loc.l("mamloop");
    loc.i(MINF_MARW0);
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, loc.t("mamloop"), 1isize));
    loc.l("mamloopend");
    to_start(&mut loc.b, false);
    // skip flags
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    // store
    loc.l("store_result");
    store_no_pack(&mut loc.b, false, false, 2, 1);
    loc.l("after_store");
    loc.i(MinInfBInstrSV::new_01_rsv(
        MINF_TBB,
        (next_start(), 1usize, 2usize),
    ));
    ifzero_pack::<&str>(&mut loc.b, true, true, 2, 1, &[]);
    let after_checkzero = loc.t("after_checkzero");
    loc.i(MinInfBInstrSV::new([
        (MINF_MARW0, (&after_checkzero, 0usize, 1usize)),
        (MINF_MARW1, (&after_checkzero, 0usize, 1usize)),
    ]));
    loc.switch(1);
    loc.l("after_checkzero");
    loc.i(MINF_TBB);
    loc.i(MINF_MARW0);
    loc.i((MINF_TBRW0, MINF_TBRW1));
    loc.l("after_setz");
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.l("clr_memaddr_loop");
    loc.i(MINF_MARW0);
    loc.i(MINF_MARF);
    loc.i(MINF_TBRF);
    loc.i(MINF_TBRF);
    loc.i(MINF_MARW0);
    loc.i(MINF_TBRF);
    loc.i((MINF_MARF, loc.t("clr_memaddr_loop"), 1isize));
    loc.l("clr_memaddr_loop_end");
    to_start(&mut loc.b, false);
    skip_pack_backward(&mut loc.b, true, 2, false, true);
    //
    loc.i(MINF_TBB);
    loc.i(MINF_TBB);
    // End. Process and instruction.
    loc.l("endx2");
    loc.i(MINF_TBB);
    loc.l("endx");
    // skip 1 before flags
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
    // to stack top
    loc.i(MINF_TBB);
    back_to_one(&mut loc.b, true);
    loc.l("end");
}

pub fn blabla_cpu_step(builder: &mut MIStdSVHBuilder) {
    blabla_pc_to_ma(builder);
    blabla_load_opcode(builder);
    blabla_load_instr_args(builder);
    blabla_ma_to_pc(builder);
    skip_pack_forward(builder, true, 2, false, false);
    for _ in 0..4 {
        builder.i(MINF_TBRF);
    }
    blabla_load_instr_indirects(builder);
    builder.call_01("blabla_to_pack1", MINF_MR);
    skip_pack_forward(builder, true, 2, false, false);
    skip_pack_forward(builder, true, 2, false, false);
    for _ in 0..4 {
        builder.i(MINF_TBRF);
    }
    blabla_execute_instr(builder);
}

pub fn blabla_cpu(builder: &mut MIStdSVHBuilder) {
    add_blabla_to_pack1(builder, 0);
    add_blabla_back_to_stack_top(builder, 0);
    add_blabla_back_to_stack_top_p2(builder, 0);
    add_blabla_back_to_stack_top_p2(builder, 1);
    add_blabla_swap_pack(builder);
    add_blabla_load_arg(builder);
    add_blabla_load_indirect(builder);
    add_blabla_back_to_bits_bits(builder);
    add_blabla_back_to_flags_end(builder);
    add_blabla_push_part(builder);
    add_blabla_pop_part(builder);
    builder.l("start");
    blabla_init(builder);
    builder.l("main_loop");
    blabla_cpu_step(builder);
    builder.i((MINF_MR, "main_loop"));
    assert!(
        builder
            .routine_handler("blabla_to_pack1")
            .borrow()
            .label_count()
            <= 4
    );
    assert!(
        builder
            .routine_handler("blabla_back_to_stack_top")
            .borrow()
            .label_count()
            <= 4
    );
    assert!(
        builder
            .routine_handler("blabla_back_to_stack_top_p2")
            .borrow()
            .label_count()
            <= 4
    );
    assert!(
        builder
            .routine_handler("blabla_back_to_stack_top_p2_1")
            .borrow()
            .label_count()
            <= 4
    );
    assert!(
        builder
            .routine_handler("blabla_swap_pack")
            .borrow()
            .label_count()
            <= 2
    );
    assert!(
        builder
            .routine_handler("blabla_back_to_bits_bits")
            .borrow()
            .label_count()
            <= 4
    );
    assert!(
        builder
            .routine_handler("blabla_back_to_flags_end")
            .borrow()
            .label_count()
            <= 4
    );
}

pub fn blabla_init_data(bits_bits: usize) -> Vec<u32> {
    assert!(bits_bits >= 2, "Too small bits bits");
    let bit_pos = (bits_bits << 1) - 1;
    let mut out = vec![0u32; (bit_pos + 1 + 31) >> 5];
    out[bit_pos >> 5] = 1 << (bit_pos & 31);
    out
}

//
#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Debug;

    #[derive(Copy, Clone, Debug)]
    pub struct DataEq<'a>(pub &'a [u32]);

    impl<'a> PartialEq for DataEq<'a> {
        fn eq(&self, other: &Self) -> bool {
            let (a, b) = (self.0, other.0);
            let len = std::cmp::max(a.len(), b.len());
            for i in 0..len {
                if *a.get(i).unwrap_or(&0) != *b.get(i).unwrap_or(&0) {
                    return false;
                }
            }
            true
        }
    }

    pub fn gen_machine(f: impl Fn(&mut MIStdSVHBuilder), opt: bool) -> MinInfMachine<usize> {
        let mut b = mi_std_sv_hbuilder_new(None, None, 1);
        f(&mut b);
        // let code = b.to_code().0;
        let (code, labels) = b.to_code();
        // let (code, labels) = if opt {
        let (code, _) = if opt {
            let (code, labels) = remove_no_impacts_many(code, (0, false), labels, 7);
            dedup_subgraphs(code, labels, Some(30), Some(8))
        } else {
            (code, labels.clone())
        };
        // for (i, c) in code.iter().enumerate() {
        //     println!("{}: {}", i, c);
        // }
        // for l in labels {
        //     println!("{}: {}", l.0, l.1);
        // }
        let table = to_table(code);
        MinInfMachine::new_with_table(table).unwrap()
    }

    pub fn gen_machine_with_labels(
        f: impl Fn(&mut MIStdSVHBuilder),
        opt: bool,
    ) -> (MinInfMachine<usize>, Vec<(String, usize)>) {
        let mut b = mi_std_sv_hbuilder_new(None, None, 1);
        f(&mut b);
        let (code, labels) = b.to_code();
        let (code, labels) = if opt {
            let (code, labels) = remove_no_impacts_many(code, (0, false), labels, 7);
            dedup_subgraphs(code, labels, Some(30), Some(8))
        } else {
            (code, labels)
        };
        // for (i, c) in code.iter().enumerate() {
        //     println!("{}: {}", i, c);
        // }
        // for l in &labels {
        //     println!("{}: {}", l.0, l.1);
        // }
        let table = to_table(code);
        (MinInfMachine::new_with_table(table).unwrap(), labels)
    }

    pub fn vec32_from_u128(v: u128, bits: usize) -> Vec<u32> {
        let mask = (1u128 << 32) - 1;
        (0..(bits + 31) >> 5)
            .map(|i| u32::try_from((v >> (i << 5)) & mask).unwrap())
            .collect()
    }

    macro_rules! bitmask_xx {
        ($name:ident, $t:ty) => {
            #[inline]
            pub fn $name<T>(sh: T) -> $t
            where
                u8: TryFrom<T>,
                T: TryFrom<u32> + PartialOrd + Ord,
                <u8 as TryFrom<T>>::Error: Debug,
                <T as TryFrom<u32>>::Error: Debug,
            {
                if sh < T::try_from(<$t>::BITS).unwrap() {
                    (<$t>::from(1u8) << u8::try_from(sh).unwrap()) - 1
                } else {
                    <$t>::MAX
                }
            }
        };
    }

    bitmask_xx!(bitmask128, u128);

    fn blabla_tb_data(
        first_shift: usize,
        bits_bits: usize,
        flags: u8,
        r0: u128,
        r1: u128,
        pc: u128,
        sp: u128,
        opcode: u8,
    ) -> Vec<u32> {
        let shift = first_shift + INT_STACK_LEN;
        let wlen = 1 << bits_bits;
        let data_bits = shift + 1 + 3 + bits_bits + 6 * wlen + 6;
        let mut data = vec![0; (data_bits + 31) >> 5];
        for one_pos in [
            first_shift,
            shift,
            shift + bits_bits,
            shift + bits_bits + 1 + 2,
            shift + bits_bits + 1 + 3 + 3 * wlen - 1,
            shift + bits_bits + 1 + 3 + 6 * wlen - 1,
            shift + bits_bits + 1 + 3 + 6 * wlen + 5,
        ] {
            data[one_pos >> 5] |= 1 << (one_pos & 31);
        }
        let flag_pos = shift + bits_bits + 1;
        // flags
        for bit in 0..2 {
            let pos = flag_pos + bit;
            data[pos >> 5] |= u32::from((flags >> bit) & 1) << (pos & 31);
        }
        let pack0_pos = shift + bits_bits + 1 + 3;
        // set pack: R0, R1.
        for bit in 0..wlen {
            let pos = pack0_pos + 3 * bit;
            data[pos >> 5] |= u32::try_from((r0 >> bit) & 1).unwrap() << (pos & 31);
            let pos = pack0_pos + 3 * bit + 1;
            data[pos >> 5] |= u32::try_from((r1 >> bit) & 1).unwrap() << (pos & 31);
        }
        // set pack: PC, SP.
        let pack1_pos = shift + bits_bits + 1 + 3 + 3 * wlen;
        for bit in 0..wlen {
            let pos = pack1_pos + 3 * bit;
            data[pos >> 5] |= u32::try_from((pc >> bit) & 1).unwrap() << (pos & 31);
            let pos = pack1_pos + 3 * bit + 1;
            data[pos >> 5] |= u32::try_from((sp >> bit) & 1).unwrap() << (pos & 31);
        }
        let opcode_pos = shift + bits_bits + 1 + 3 + 6 * wlen;
        for bit in 0..5 {
            let pos = opcode_pos + bit;
            data[pos >> 5] |= ((u32::from(opcode) >> bit) & 1) << (pos & 31);
        }
        data
    }

    #[test]
    fn test_blabla_init() {
        let machine = gen_machine(
            |builder| {
                blabla_init(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        for tb_pos in [0usize, 5, 15] {
            for bits_bits in 2..7 {
                let mut machine = machine.clone();
                machine.mem_address = blabla_init_data(bits_bits);
                machine.temp_buffer_pos = u64::try_from(tb_pos).unwrap();
                machine.execute();
                let exp_tb_data = blabla_tb_data(tb_pos, bits_bits, 0, 0, 0, 0, u128::MAX, 0);
                assert_eq!(
                    DataEq(&vec![]),
                    DataEq(&machine.mem_address),
                    "{} {}",
                    tb_pos,
                    bits_bits
                );
                assert_eq!(0, machine.mem_address_pos, "{} {}", tb_pos, bits_bits);
                assert_eq!(
                    DataEq(&exp_tb_data),
                    DataEq(&machine.temp_buffer),
                    "{} {}",
                    tb_pos,
                    bits_bits
                );
                assert_eq!(
                    u64::try_from(tb_pos).unwrap(),
                    machine.temp_buffer_pos,
                    "{} {}",
                    tb_pos,
                    bits_bits
                );
            }
        }
    }

    #[test]
    fn test_blabla_pc_to_ma() {
        let machine = gen_machine(
            |builder| {
                add_blabla_to_pack1(builder, 0);
                blabla_pc_to_ma(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        for tb_pos in [0usize, 5, 15] {
            for bits_bits in 2..7 {
                let wlen = 1 << bits_bits;
                let mut machine = machine.clone();
                let pc_value = 384940115450055910194u128;
                let exp_tb = blabla_tb_data(tb_pos, bits_bits, 0, 3482, 58531, pc_value, 48589, 0);
                machine.temp_buffer = exp_tb.clone();
                machine.temp_buffer_pos = u64::try_from(tb_pos).unwrap();
                machine.execute();
                let exp_tb_pos =
                    u64::try_from(tb_pos + INT_STACK_LEN + bits_bits + 1 + 3 + 6 * wlen).unwrap();
                assert_eq!(0, machine.mem_address_pos, "{} {}", tb_pos, bits_bits);
                assert_eq!(
                    exp_tb_pos, machine.temp_buffer_pos,
                    "{} {}",
                    tb_pos, bits_bits
                );
                let exp_ma = vec32_from_u128((pc_value & bitmask128(wlen)) << 2, wlen + 2);
                assert_eq!(
                    DataEq(&exp_ma),
                    DataEq(&machine.mem_address),
                    "{} {}",
                    tb_pos,
                    bits_bits
                );
                assert_eq!(
                    DataEq(&exp_tb),
                    DataEq(&machine.temp_buffer),
                    "{} {}",
                    tb_pos,
                    bits_bits
                );
            }
        }
    }

    #[test]
    fn test_blabla_load_opcode() {
        let machine = gen_machine(
            |builder| {
                blabla_load_opcode(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        for tb_pos in [0usize, 5, 15] {
            for bits_bits in 2..7 {
                for opcode in (0..15).chain(16..32) {
                    let wlen = 1 << bits_bits;
                    let mut machine = machine.clone();
                    let opcode_data = if opcode < 16 {
                        opcode & 15
                    } else {
                        15 | ((opcode & 15) << 4)
                    };
                    machine.write_memory(vec![0], &vec![opcode_data]);
                    let tb_start = tb_pos + INT_STACK_LEN + bits_bits + 1 + 3 + 6 * wlen;
                    machine.temp_buffer_pos = u64::try_from(tb_start).unwrap();
                    machine.temp_buffer =
                        blabla_tb_data(tb_pos, bits_bits, 0, 3482, 58531, 4848392191, 48589, 0);
                    let exp_tb = blabla_tb_data(
                        tb_pos,
                        bits_bits,
                        0,
                        3482,
                        58531,
                        4848392191,
                        48589,
                        u8::try_from(opcode).unwrap(),
                    );
                    machine.execute();
                    let exp_ma = if opcode < 16 { vec![4] } else { vec![8] };
                    assert_eq!(
                        0, machine.mem_address_pos,
                        "{} {} {}",
                        tb_pos, bits_bits, opcode
                    );
                    assert_eq!(
                        u64::try_from(tb_start + 5 - 1).unwrap(),
                        machine.temp_buffer_pos,
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        opcode
                    );
                    assert_eq!(
                        DataEq(&exp_ma),
                        DataEq(&machine.mem_address),
                        "{} {}",
                        tb_pos,
                        bits_bits
                    );
                    assert_eq!(
                        DataEq(&exp_tb),
                        DataEq(&machine.temp_buffer),
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        opcode
                    );
                }
            }
        }
    }

    fn decode_arg(arg_data: u128) -> (u32, u128) {
        let nibble_count = (u128::BITS - arg_data.leading_zeros()) >> 2;
        let arg_value =
            (0..nibble_count).fold(0u128, |a, i| a | (((arg_data >> (4 * i)) & 7) << (3 * i)));
        (nibble_count, arg_value)
    }

    #[test]
    fn test_blabla_load_arg() {
        let (machine, labels) = gen_machine_with_labels(
            |builder| {
                add_blabla_to_pack1(builder, 0);
                add_blabla_back_to_stack_top(builder, 0);
                add_blabla_swap_pack(builder);
                add_blabla_load_arg(builder);
                builder.call_01("blabla_load_arg", MINF_MR);
                builder.i(MINF_STOP);
            },
            true,
        );
        let fail_pos = u64::try_from(
            labels[labels
                .binary_search_by_key(&"blabla_load_arg:fail", |(label, _)| label)
                .unwrap()]
            .1,
        )
        .unwrap();
        for tb_pos in [0usize, 5, 15] {
            for bits_bits in 3..7 {
                for arg_data in [
                    0xdu128,
                    0xa,
                    0xb,
                    0xe3,
                    0xa52,
                    0xd253,
                    0x92141,
                    0xe7453016,
                    0xf1631016350173,
                    0xc0123456701234567,
                ] {
                    let wlen = 1 << bits_bits;
                    let (nibble_count, arg_value) = decode_arg(arg_data);
                    // println!("Nibble count: {}: {:016o}", nibble_count, arg_value);
                    let mut machine = machine.clone();
                    let ma_start = 0xd620;
                    machine.mem_address = vec![ma_start];
                    machine.write_memory(vec![0xd620], &vec32_from_u128(arg_data, 128));
                    machine.temp_buffer =
                        blabla_tb_data(tb_pos, bits_bits, 0, 1133482, 84892, 3834911, 945811, 0);
                    machine.temp_buffer_pos = u64::try_from(tb_pos).unwrap();
                    machine.execute();
                    assert_eq!(
                        0, machine.mem_address_pos,
                        "{} {} {:x}",
                        tb_pos, bits_bits, arg_data
                    );
                    let exp_fail = 3 * nibble_count > wlen;
                    println!(
                        "Fail: {} {} {} {} {}",
                        wlen,
                        3 * nibble_count,
                        exp_fail,
                        fail_pos + 1,
                        machine.state_u64()
                    );
                    assert_eq!(exp_fail, fail_pos + 1 == machine.state_u64());
                    if !exp_fail {
                        assert_eq!(
                            u64::try_from(tb_pos).unwrap(),
                            machine.temp_buffer_pos,
                            "{} {} {:x}",
                            tb_pos,
                            bits_bits,
                            arg_data
                        );
                        assert_eq!(
                            DataEq(&vec![ma_start + 4 * nibble_count]),
                            DataEq(&machine.mem_address),
                            "{} {} {:x}",
                            tb_pos,
                            bits_bits,
                            arg_data
                        );
                        let mut exp_tb = blabla_tb_data(
                            tb_pos, bits_bits, 0, 84892, arg_value, 3834911, 945811, 0,
                        );
                        exp_tb[0] &= !(1 << tb_pos); // clear bit at start of stack
                        assert_eq!(
                            DataEq(&exp_tb),
                            DataEq(&machine.temp_buffer),
                            "{} {} {:x}",
                            tb_pos,
                            bits_bits,
                            arg_data
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn test_blabla_load_instr_args() {
        let machine = gen_machine(
            |builder| {
                add_blabla_to_pack1(builder, 0);
                add_blabla_back_to_stack_top(builder, 0);
                add_blabla_back_to_stack_top_p2(builder, 0);
                add_blabla_swap_pack(builder);
                add_blabla_load_arg(builder);
                blabla_load_instr_args(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        for tb_pos in [0usize, 5, 15] {
            for (bits_bits, opcode, arg0, arg1) in [
                (5usize, 0u8, Some(0xcu128), Some(0xd3u128)),
                (5, 1u8, Some(0xa456), Some(0xd32)),
                (5, 2u8, Some(0xb156), Some(0xd63025)),
                (5, 3u8, Some(0xe1602), Some(0xd65521)),
                (5, 4u8, Some(0xf427), Some(0x95423)),
                (5, 5u8, Some(0x8546), Some(0xe113)),
                (5, 6u8, Some(0x8546), Some(0xb441)),
                (5, 7u8, Some(0xa5750), Some(0xc6541)),
                (5, 8u8, Some(0xa3751), None),
                (5, 9u8, Some(0xc2751), None),
                (5, 10u8, Some(0xe431), None),
                (5, 11u8, Some(0xd014), None),
                (5, 12u8, Some(0xd326), None),
                (5, 13u8, Some(0xc667), None),
                (5, 14u8, Some(0xd320), None),
                (5, 16u8, Some(0xa0521), None),
                (5, 17u8, Some(0xb026), None),
                (5, 18u8, Some(0xc556), None),
                (5, 19u8, None, None),
                (5, 20u8, None, None),
                (5, 21u8, None, None),
                (5, 22u8, None, None),
                (5, 23u8, None, None),
                (4, 0u8, Some(0xcu128), Some(0xd3u128)),
                (4, 1u8, Some(0xa456), Some(0xd32)),
                (4, 2u8, Some(0xb156), Some(0xd325)),
                (4, 3u8, Some(0xe1602), Some(0xd621)),
                (4, 4u8, Some(0xf427), Some(0x9523)),
                (4, 5u8, Some(0x8546), Some(0xe113)),
                (4, 6u8, Some(0x8546), Some(0xb441)),
                (4, 7u8, Some(0xa5750), Some(0xc6541)),
                (4, 8u8, Some(0xa3751), None),
                (4, 9u8, Some(0xc2751), None),
                (4, 10u8, Some(0xe431), None),
                (4, 11u8, Some(0xd014), None),
                (4, 12u8, Some(0xd326), None),
                (4, 13u8, Some(0xc667), None),
                (4, 14u8, Some(0xd320), None),
                (4, 16u8, Some(0xa0521), None),
                (4, 17u8, Some(0xb026), None),
                (5, 18u8, Some(0xc556), None),
                (4, 19u8, None, None),
                (4, 20u8, None, None),
                (4, 21u8, None, None),
                (4, 22u8, None, None),
                (4, 23u8, None, None),
            ] {
                let wlen = 1 << bits_bits;
                // let nibble_count = (u128::BITS - arg0.leading_zeros()) >> 2;
                // let arg0_value = (0..nibble_count)
                //     .fold(0u128, |a, i| a | (((arg0 >> (4 * i)) & 7) << (3 * i)));
                let arg0dec = arg0.map(|x| decode_arg(x));
                let arg1dec = arg1.map(|x| decode_arg(x));
                let mut machine = machine.clone();
                let (code, code_len) = {
                    let code = 0u128;
                    let code_len = 0;
                    let (code, code_len) = if let Some((nibble_count, _)) = arg0dec {
                        (
                            code | (arg0.unwrap() << code_len),
                            code_len + 4 * nibble_count,
                        )
                    } else {
                        (code, code_len)
                    };
                    let (code, code_len) = if let Some((nibble_count, _)) = arg1dec {
                        (
                            code | (arg1.unwrap() << code_len),
                            code_len + 4 * nibble_count,
                        )
                    } else {
                        (code, code_len)
                    };
                    (code, usize::try_from(code_len).unwrap())
                };
                let ma_start = 0xd620;
                println!("Code: {:016x}, CodeLen: {}", code, code_len);
                machine.mem_address = vec![ma_start];
                machine.write_memory(vec![0xd620], &vec32_from_u128(code, code_len));
                machine.temp_buffer = blabla_tb_data(
                    tb_pos, bits_bits, 0, 1133482, 84892, 3834911, 945811, opcode,
                );
                machine.temp_buffer_pos =
                    u64::try_from(tb_pos + INT_STACK_LEN + bits_bits + 1 + 3 + 6 * wlen + 4)
                        .unwrap();
                machine.execute();
                let code_len = u32::try_from(code_len).unwrap();
                assert_eq!(
                    0, machine.mem_address_pos,
                    "{} {} {}",
                    tb_pos, bits_bits, opcode
                );
                assert_eq!(
                    DataEq(&vec![0xd620u32 + code_len]),
                    DataEq(&machine.mem_address),
                    "{} {} {}",
                    tb_pos,
                    bits_bits,
                    opcode
                );
                assert_eq!(
                    u64::try_from(tb_pos).unwrap(),
                    machine.temp_buffer_pos,
                    "{} {} {}",
                    tb_pos,
                    bits_bits,
                    opcode
                );
                let exp_tb = if let Some((_, arg0_value)) = arg0dec {
                    if let Some((_, arg1_value)) = arg1dec {
                        blabla_tb_data(
                            tb_pos, bits_bits, 0, arg0_value, arg1_value, 3834911, 945811, opcode,
                        )
                    } else {
                        blabla_tb_data(
                            tb_pos, bits_bits, 0, 84892, arg0_value, 3834911, 945811, opcode,
                        )
                    }
                } else {
                    assert!(!arg0dec.is_some(), "{} {} {}", tb_pos, bits_bits, opcode);
                    blabla_tb_data(
                        tb_pos, bits_bits, 0, 1133482, 84892, 3834911, 945811, opcode,
                    )
                };
                assert_eq!(
                    DataEq(&exp_tb),
                    DataEq(&machine.temp_buffer),
                    "{} {} {}",
                    tb_pos,
                    bits_bits,
                    opcode
                );
            }
        }
    }

    #[test]
    fn test_blabla_ma_to_pc() {
        let (machine, labels) = gen_machine_with_labels(
            |builder| {
                add_blabla_to_pack1(builder, 0);
                blabla_ma_to_pc(builder);
                builder.l("end");
                builder.i(MINF_STOP);
                builder.i(MINF_STOP);
            },
            false,
        );
        let end_pos = u64::try_from(
            labels[labels
                .binary_search_by_key(&"end", |(label, _)| label)
                .unwrap()]
            .1,
        )
        .unwrap();
        for tb_pos in [0usize, 5, 15] {
            for (bits_bits, pc) in [
                (3, 0x23u128),
                (3, 0x1da),
                (4, 0x55e8),
                (4, 0x67e8),
                (4, 0x167e8),
                (5, 0x9a939103),
                (5, 0x1d0a8940),
                (6, 0x9d0da04bca021d),
            ] {
                let wlen = 1 << bits_bits;
                let mut machine = machine.clone();
                machine.temp_buffer_pos = u64::try_from(tb_pos).unwrap();
                machine.temp_buffer =
                    blabla_tb_data(tb_pos, bits_bits, 0, 834491, 18011, 845810, 90381, 0);
                machine.mem_address = vec32_from_u128(pc << 2, wlen + 2);
                machine.execute();
                if pc >= (1 << wlen) {
                    assert_ne!(u64::try_from(end_pos + 1).unwrap(), machine.state_u64());
                } else {
                    assert_eq!(u64::try_from(end_pos + 1).unwrap(), machine.state_u64());
                    assert_eq!(
                        0, machine.mem_address_pos,
                        "{} {} {}",
                        tb_pos, bits_bits, pc
                    );
                    assert_eq!(
                        u64::try_from(tb_pos + INT_STACK_LEN + bits_bits + 1 + 3 + 3 * wlen)
                            .unwrap(),
                        machine.temp_buffer_pos,
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        pc
                    );
                    let fixed_pc = if wlen < 128 {
                        // clear bit after pc
                        pc & !(1 << wlen)
                    } else {
                        pc
                    };
                    assert_eq!(
                        DataEq(&vec32_from_u128(fixed_pc << 2, wlen + 2)),
                        DataEq(&machine.mem_address),
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        pc
                    );
                    let exp_tb = blabla_tb_data(tb_pos, bits_bits, 0, 834491, 18011, pc, 90381, 0);
                    assert_eq!(
                        DataEq(&exp_tb),
                        DataEq(&machine.temp_buffer),
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        pc
                    );
                }
            }
        }
    }

    pub fn vecu32_bit_shift(input: Vec<u32>, shift: usize) -> Vec<u32> {
        let input_len = input.len();
        let new_len = input_len + ((shift + 31) >> 5);
        let mut out = vec![0; new_len];
        let shift_words = shift >> 5;
        let shift_bits = shift & 31;
        if (shift & 31) != 0 {
            let mut prev = 0;
            for i in 0..input_len {
                out[shift_words + i] = (prev >> (32 - shift_bits)) | (input[i] << shift_bits);
                prev = input[i];
            }
            out[shift_words + input_len] = prev >> (32 - shift_bits);
        } else {
            out[shift_words..shift_words + input_len].copy_from_slice(&input);
        }
        out
    }

    pub fn u128_from_vec32(v: &[u32]) -> u128 {
        v.into_iter()
            .enumerate()
            .fold(0u128, |a, (i, x)| a | ((*x as u128) << (32 * i)))
    }

    pub fn machine_read_mem_cell(machine: &MinInfMachine<usize>, wlenb: usize, addr: u128) -> u128 {
        assert!(wlenb <= 7);
        let wlen = 1 << wlenb;
        let mut maddr = vecu32_bit_shift(vec32_from_u128(addr, 128), wlenb);
        let mut maddr_end = vecu32_bit_shift(vec32_from_u128(addr + 1, 128), wlenb);
        let addr_mod = maddr[0] & 31;
        maddr[0] &= !31;
        if (maddr_end[0] & 31) != 0 {
            // add 32 to maddr_end
            let (v, carry) = (maddr_end[0] & !31).overflowing_add(32);
            maddr_end[0] = v;
            if carry {
                let mut add1 = true;
                for mv in &mut maddr_end[1..] {
                    let (v, ov) = mv.overflowing_add(1);
                    *mv = v;
                    if !ov {
                        add1 = false;
                        break;
                    }
                }
                if add1 {
                    maddr_end.push(1);
                }
            }
        }
        let mask = if wlen < 128 {
            (1u128 << wlen) - 1
        } else {
            u128::MAX
        };
        let words = machine.read_memory(maddr, maddr_end);
        if addr_mod != 0 {
            ((words[0] >> addr_mod) as u128) & mask
        } else {
            u128_from_vec32(&words) & mask
        }
    }

    pub fn machine_write_mem_cell(
        machine: &mut MinInfMachine<usize>,
        wlenb: usize,
        addr: u128,
        value: u128,
    ) {
        assert!(wlenb <= 7);
        let wlen = 1 << wlenb;
        let mut maddr = vecu32_bit_shift(vec32_from_u128(addr, 128), wlenb);
        let mut maddr_end = vecu32_bit_shift(vec32_from_u128(addr + 1, 128), wlenb);
        let addr_mod = maddr[0] & 31;
        maddr[0] &= !31;
        if (maddr_end[0] & 31) != 0 {
            // add 32 to maddr_end
            let (v, carry) = (maddr_end[0] & !31).overflowing_add(32);
            maddr_end[0] = v;
            if carry {
                let mut add1 = true;
                for mv in &mut maddr_end[1..] {
                    let (v, ov) = mv.overflowing_add(1);
                    *mv = v;
                    if !ov {
                        add1 = false;
                        break;
                    }
                }
                if add1 {
                    maddr_end.push(1);
                }
            }
        }
        let mask = if wlen < 128 {
            (1u128 << wlen) - 1
        } else {
            u128::MAX
        };
        if wlen < 32 {
            let mask32 = u32::try_from(mask).unwrap();
            let mut words = machine.read_memory(maddr.clone(), maddr_end);
            words[0] = (words[0] & !(mask32 << addr_mod))
                | u32::try_from((value & mask) << addr_mod).unwrap();
            machine.write_memory(maddr, &words);
        } else {
            let words = vec32_from_u128(value, wlen);
            machine.write_memory(maddr, &words);
        }
    }

    #[test]
    fn test_blabla_load_indirect() {
        let machine = gen_machine(
            |builder| {
                add_blabla_to_pack1(builder, 0);
                add_blabla_back_to_stack_top(builder, 0);
                add_blabla_back_to_stack_top(builder, 1);
                add_blabla_swap_pack(builder);
                add_blabla_load_indirect(builder);
                builder.call_01("blabla_load_indirect", MINF_MR);
                builder.i(MINF_STOP);
            },
            true,
        );
        for tb_pos in [0usize, 5, 15] {
            for (bits_bits, indaddr, value) in [
                (3usize, 0xdau128, 0x19u128),
                (3, 0x5e, 0x9d),
                (4, 0x48a0, 0xeca2),
                (4, 0x0427, 0x6c0d),
                (5, 289440291, 128301101),
                (5, 0xcda89e39, 0x5c092b31),
                (6, 3849410102939031, 945485289290111),
            ] {
                let wlen = 1 << bits_bits;
                let mut machine = machine.clone();
                machine.temp_buffer_pos = u64::try_from(tb_pos).unwrap();
                machine.temp_buffer =
                    blabla_tb_data(tb_pos, bits_bits, 0, 834491, indaddr, 845810, 90381, 0);
                machine_write_mem_cell(&mut machine, bits_bits, indaddr, value);
                println!("TC: {} {} {} {}", tb_pos, bits_bits, indaddr, value);
                // println!("{}", machine.clone().to_toml().unwrap());
                machine.execute();
                assert_eq!(
                    0, machine.mem_address_pos,
                    "{} {} {} {}",
                    tb_pos, bits_bits, indaddr, value
                );
                assert_eq!(
                    u64::try_from(tb_pos).unwrap(),
                    machine.temp_buffer_pos,
                    "{} {} {} {}",
                    tb_pos,
                    bits_bits,
                    indaddr,
                    value
                );
                assert_eq!(
                    DataEq(&vec32_from_u128(
                        (indaddr << bits_bits) + u128::try_from(wlen).unwrap() - 1,
                        wlen + bits_bits
                    )),
                    DataEq(&machine.mem_address),
                    "{} {} {} {}",
                    tb_pos,
                    bits_bits,
                    indaddr,
                    value
                );
                let mut exp_tb =
                    blabla_tb_data(tb_pos, bits_bits, 0, value, 834491, 845810, 90381, 0);
                exp_tb[0] &= !(1 << tb_pos); // clear bit at start of stack
                assert_eq!(
                    DataEq(&exp_tb),
                    DataEq(&machine.temp_buffer),
                    "{} {} {} {}",
                    tb_pos,
                    bits_bits,
                    indaddr,
                    value
                );
            }
        }
    }

    #[test]
    fn test_blabla_load_instr_indirects() {
        let machine = gen_machine(
            |builder| {
                add_blabla_back_to_stack_top(builder, 0);
                add_blabla_back_to_stack_top_p2(builder, 1);
                add_blabla_swap_pack(builder);
                add_blabla_load_indirect(builder);
                blabla_load_instr_indirects(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        for tb_pos in [0usize, 5, 15] {
            for (bits_bits, opcode, arg0val0, arg1val0, arg0val1, arg1val1, arg01val2) in [
                (
                    5usize,
                    0u8,
                    8349021u128,
                    834492u128,
                    Some(940151u128),
                    Some(9380491u128),
                    Some((436521u128, 884573u128)),
                ),
                (5, 1, 11084590, 89458290, Some(442215), Some(58965819), None),
                (
                    5,
                    2,
                    95859021,
                    34540821,
                    Some(4844801),
                    Some(184021546),
                    None,
                ),
                (
                    5,
                    3,
                    8485921,
                    854569490,
                    Some(29048501),
                    Some(70484902),
                    None,
                ),
                (
                    5,
                    4,
                    110109293,
                    38505025,
                    Some(95589507),
                    Some(58560599),
                    None,
                ),
                (5, 5, 4058047, 38548502, Some(5620052), Some(85578592), None),
                (5, 6, 81569602, 49687048, Some(3945031), Some(3208426), None),
                (5, 7, 8945895, 58689522, None, Some(660239024), None),
                (5, 8, 810389403, 1218933023, None, Some(823034893), None),
                (5, 9, 956049127, 59695638, None, Some(65489305), None),
                (5, 10, 988054913, 55095038, None, None, None),
                (5, 11, 89459521, 9045802, None, None, None),
                (5, 12, 39505044, 5969301, None, None, None),
                (5, 13, 405069421, 2705932104, None, None, None),
                (5, 14, 790604926, 89687045, None, None, None),
                (5, 16, 895696003, 540586010, None, Some(35485511), None),
                (5, 17, 945678502, 956049215, None, Some(84505054), None),
                (5, 18, 4859319, 48595921, None, Some(58590239), None),
                (5, 19, 3459540, 596960307, None, None, None),
                (5, 20, 94595036, 789609068, None, None, None),
                (5, 21, 558934926, 3849291, None, None, None),
                (5, 22, 8945301, 89459402, None, None, None),
                (5, 23, 894502021, 54959059, None, None, None),
                // 16-bit
                (
                    4,
                    0,
                    3895,
                    13449,
                    Some(50931),
                    Some(62039),
                    Some((45913, 38933)),
                ),
                (4, 1, 3941, 48540, Some(3893), Some(7704), None),
                (4, 7, 4401, 44907, None, Some(38821), None),
            ] {
                let wlen = 1 << bits_bits;
                let mut machine = machine.clone();
                machine.temp_buffer_pos =
                    u64::try_from(tb_pos + INT_STACK_LEN + bits_bits + 1 + 3 + 6 * wlen + 4)
                        .unwrap();
                machine.temp_buffer = blabla_tb_data(
                    tb_pos, bits_bits, 0, arg0val0, arg1val0, 3834911, 945811, opcode,
                );
                if let Some(val) = arg0val1 {
                    machine_write_mem_cell(&mut machine, bits_bits, arg0val0, val);
                    if let Some((val2, _)) = arg01val2 {
                        machine_write_mem_cell(&mut machine, bits_bits, val, val2);
                    }
                }
                if let Some(val) = arg1val1 {
                    machine_write_mem_cell(&mut machine, bits_bits, arg1val0, val);
                    if let Some((_, val2)) = arg01val2 {
                        machine_write_mem_cell(&mut machine, bits_bits, val, val2);
                    }
                }
                println!("TC: {} {} {}", tb_pos, bits_bits, opcode);
                machine.execute();
                assert_eq!(
                    0, machine.mem_address_pos,
                    "{} {} {}",
                    tb_pos, bits_bits, opcode
                );
                assert_eq!(
                    u64::try_from(tb_pos).unwrap(),
                    machine.temp_buffer_pos,
                    "{} {} {}",
                    tb_pos,
                    bits_bits,
                    opcode
                );
                let addr = if arg01val2.is_some() {
                    arg0val1.unwrap()
                } else if arg0val1.is_some() {
                    arg0val0
                } else if arg1val1.is_some() {
                    arg1val0
                } else {
                    0
                };
                println!("Addr: {} {} {}: {}", tb_pos, bits_bits, opcode, addr);
                let wlen128 = u128::try_from(wlen).unwrap();
                if arg0val1.is_some() || arg1val1.is_some() {
                    assert_eq!(
                        DataEq(&vec32_from_u128(
                            (addr << bits_bits) + wlen128 - 1,
                            wlen + 5
                        )),
                        DataEq(&machine.mem_address),
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        opcode
                    );
                } else {
                    assert_eq!(
                        DataEq(&vec32_from_u128(addr << bits_bits, wlen + 5)),
                        DataEq(&machine.mem_address),
                        "{} {} {}",
                        tb_pos,
                        bits_bits,
                        opcode
                    );
                };
                let exp_tb = if let Some((val0, val1)) = arg01val2 {
                    blabla_tb_data(tb_pos, bits_bits, 0, val0, val1, 3834911, 945811, opcode)
                } else if let Some(val0) = arg0val1 {
                    blabla_tb_data(
                        tb_pos,
                        bits_bits,
                        0,
                        val0,
                        arg1val1.unwrap(),
                        3834911,
                        945811,
                        opcode,
                    )
                } else if let Some(val1) = arg1val1 {
                    blabla_tb_data(
                        tb_pos, bits_bits, 0, val1, arg0val0, 3834911, 945811, opcode,
                    )
                } else {
                    blabla_tb_data(
                        tb_pos, bits_bits, 0, arg0val0, arg1val0, 3834911, 945811, opcode,
                    )
                };
                assert_eq!(
                    DataEq(&exp_tb),
                    DataEq(&machine.temp_buffer),
                    "{} {} {}",
                    tb_pos,
                    bits_bits,
                    opcode
                );
            }
        }
    }

    pub fn pack_data_1(
        bits: usize,
        shift: usize,
        field_num: usize,
        datas: &[(usize, u128)],
        before: u32,
    ) -> Vec<u32> {
        let total_bits = shift + (field_num + 1) * bits + 32;
        let mut out_data = vec![0u32; (total_bits + 31) >> 5];
        if shift < 32 {
            out_data[0] = before & ((1u32 << shift) - 1);
        } else {
            out_data[0] = before;
        }
        for (fno, data) in datas {
            for bit in 0..bits {
                let obit = shift + (field_num + 1) * bit + fno;
                out_data[obit >> 5] |= (u32::try_from((data >> bit) & 1).unwrap()) << (obit & 31);
            }
        }
        let obit = shift + (field_num + 1) * bits - 1;
        out_data[obit >> 5] |= 1 << (obit & 31);
        out_data
    }

    #[test]
    fn test_andorxor_2pack() {
        let machine = gen_machine(
            |builder| {
                andorxor_2pack(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        for op in 0..4u32 {
            let bits = 5;
            for av in 0..1 << bits {
                for bv in 0..1 << bits {
                    let mut machine = machine.clone();
                    machine.mem_address = vec![op];
                    machine.temp_buffer_pos = 1;
                    machine.temp_buffer = pack_data_1(bits, 1, 2, &[(0, av), (1, bv)], 1);
                    println!("TC: {} {} {}", op, av, bv);
                    machine.execute();
                    assert_eq!(0, machine.mem_address_pos, "{} {} {}", op, av, bv);
                    let exp_tb_pos = u64::try_from(3 * bits + 1).unwrap();
                    assert_eq!(exp_tb_pos, machine.temp_buffer_pos, "{} {} {}", op, av, bv);
                    assert_eq!(
                        DataEq(&vec![op]),
                        DataEq(&machine.mem_address),
                        "{} {} {}",
                        op,
                        av,
                        bv
                    );
                    let cv = match op {
                        0 => av & bv,
                        1 | 3 => av ^ bv,
                        2 => av | bv,
                        _ => {
                            panic!("Unexpected!");
                        }
                    };
                    let exp_tb = pack_data_1(bits, 1, 2, &[(0, av), (1, cv)], 1);
                    assert_eq!(
                        DataEq(&exp_tb),
                        DataEq(&machine.temp_buffer),
                        "{} {} {}",
                        op,
                        av,
                        bv
                    );
                }
            }
        }
    }

    #[test]
    fn test_ror_2pack() {
        let machine = gen_machine(
            |builder| {
                ror_2pack(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        let bits = 5usize;
        for carry in 0..2 {
            for av in 0..1 << bits {
                let mut machine = machine.clone();
                machine.mem_address = vec![carry];
                machine.temp_buffer_pos = u64::try_from(1 + 3 * bits - 1).unwrap();
                machine.temp_buffer = pack_data_1(bits, 1, 2, &[(0, av), (1, 55422)], 1);
                println!("TC: {} {}", carry, av);
                machine.execute();
                assert_eq!(0, machine.mem_address_pos, "{} {}", carry, av);
                assert_eq!(0, machine.temp_buffer_pos, "{} {}", carry, av);
                assert_eq!(
                    DataEq(&vec![u32::try_from(av & 1).unwrap()]),
                    DataEq(&machine.mem_address),
                    "{} {}",
                    carry,
                    av,
                );
                let out = (av >> 1) | u128::from(carry << (bits - 1));
                let exp_tb = pack_data_1(bits, 1, 2, &[(0, av), (1, out)], 1);
                assert_eq!(
                    DataEq(&exp_tb),
                    DataEq(&machine.temp_buffer),
                    "{} {}",
                    carry,
                    av,
                );
            }
        }
    }

    #[test]
    fn test_ma_tb0_2pack() {
        let machine = gen_machine(
            |builder| {
                ma_tb0_adc_2pack(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        let bits = 5;
        for av in 0..1 << bits {
            for bv in 0..1 << bits {
                let mut machine = machine.clone();
                machine.temp_buffer_pos = 1;
                machine.mem_address = vec![u32::try_from(av).unwrap()];
                machine.temp_buffer = pack_data_1(bits, 1, 2, &[(0, bv), (1, 22)], 1);
                println!("TC: {} {}", av, bv);
                machine.execute();
                assert_eq!(
                    u64::try_from(bits).unwrap(),
                    machine.mem_address_pos,
                    "{} {}",
                    av,
                    bv
                );
                let exp_tb_pos = u64::try_from(3 * bits + 1).unwrap();
                assert_eq!(exp_tb_pos, machine.temp_buffer_pos, "{} {}", av, bv);
                assert_eq!(
                    DataEq(&vec![u32::try_from(av).unwrap()]),
                    DataEq(&machine.mem_address),
                    "{} {}",
                    av,
                    bv
                );
                let cv = (av + bv) & 31;
                let exp_tb = pack_data_1(bits, 1, 2, &[(0, cv), (1, 22)], 1);
                assert_eq!(
                    DataEq(&exp_tb),
                    DataEq(&machine.temp_buffer),
                    "{} {}",
                    av,
                    bv
                );
            }
        }
    }

    #[test]
    fn test_blabla_sp_to_ma_dec() {
        let machine = gen_machine(
            |builder| {
                builder.i(MinInfBInstrSV::new_01_rsv(MINF_MR, ("start", 1, 2usize)));
                builder.switch(2);
                builder.l("start");
                blabla_sp_to_ma_dec(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        let bits = 5usize;
        for av in 0..1 << bits {
            let mut machine = machine.clone();
            machine.temp_buffer_pos = 1;
            machine.temp_buffer = pack_data_1(bits, 1, 2, &[(0, 5723), (1, av)], 1);
            machine.execute();
            assert_eq!(5, machine.mem_address_pos, "{}", av);
            let exp_tb_pos = u64::try_from(3 * bits + 1).unwrap();
            assert_eq!(exp_tb_pos, machine.temp_buffer_pos, "{}", av);
            assert_eq!(
                DataEq(&vec![u32::try_from(av).unwrap()]),
                DataEq(&machine.mem_address),
                "{}",
                av,
            );
            let out = (32 + av - 1) & 31;
            let exp_tb = pack_data_1(bits, 1, 2, &[(0, 5723), (1, out)], 1);
            assert_eq!(DataEq(&exp_tb), DataEq(&machine.temp_buffer), "{}", av,);
        }
    }

    #[test]
    fn test_blabla_sp_inc_to_ma() {
        let machine = gen_machine(
            |builder| {
                builder.i(MinInfBInstrSV::new_01_rsv(MINF_MR, ("start", 1, 2usize)));
                builder.switch(2);
                builder.l("start");
                blabla_sp_inc_to_ma(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        let bits = 5usize;
        for av in 0..1 << bits {
            let mut machine = machine.clone();
            machine.temp_buffer_pos = 1;
            machine.temp_buffer = pack_data_1(bits, 1, 2, &[(0, 5723), (1, av)], 1);
            machine.execute();
            assert_eq!(5, machine.mem_address_pos, "{}", av);
            let exp_tb_pos = u64::try_from(3 * bits + 1).unwrap();
            assert_eq!(exp_tb_pos, machine.temp_buffer_pos, "{}", av);
            let out = (av + 1) & 31;
            assert_eq!(
                DataEq(&vec![u32::try_from(out).unwrap()]),
                DataEq(&machine.mem_address),
                "{}",
                av,
            );
            let exp_tb = pack_data_1(bits, 1, 2, &[(0, 5723), (1, out)], 1);
            assert_eq!(DataEq(&exp_tb), DataEq(&machine.temp_buffer), "{}", av,);
        }
    }

    #[test]
    fn test_blabla_cpu_step() {
        let machine = gen_machine(
            |builder| {
                add_blabla_to_pack1(builder, 0);
                add_blabla_back_to_stack_top(builder, 0);
                add_blabla_back_to_stack_top_p2(builder, 0);
                add_blabla_back_to_stack_top_p2(builder, 1);
                add_blabla_swap_pack(builder);
                add_blabla_load_arg(builder);
                add_blabla_load_indirect(builder);
                add_blabla_back_to_bits_bits(builder);
                add_blabla_back_to_flags_end(builder);
                add_blabla_push_part(builder);
                add_blabla_pop_part(builder);
                builder.l("main_loop");
                blabla_cpu_step(builder);
                builder.i(MINF_STOP);
            },
            true,
        );
        struct TestCase {
            bits_bits: usize,
            flags: u8,
            pc: u128,
            sp: u128, // stack pointer
            mem_writes: Vec<(u128, u128)>,
            exp_flags: u8,
            exp_pc: u128,
            exp_sp: u128, // stack pointer
            exp_mem_reads: Vec<(u128, u128)>,
        }
        for tb_pos in [0usize, 5, 15] {
            for (i, tc) in [
                // opcode 0: MOV [[imm]],[[imm]]
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![
                        (0, 0xda0),
                        (2, 484921),
                        (5, 8405103),
                        (484921, 84949210),
                        (8405103, 1945059105),
                    ],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(484921, 1945059105), (8405103, 1945059105)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 3,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![
                        (0, 0xda0),
                        (2, 484921),
                        (5, 8405103),
                        (484921, 84949210),
                        (8405103, 1945059105),
                    ],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(484921, 1945059105), (8405103, 1945059105)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![
                        (0, 0xda0),
                        (2, 484921),
                        (5, 8405103),
                        (484921, 84949210),
                        (8405103, 0),
                    ],
                    exp_flags: 2,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(484921, 0), (8405103, 0)],
                },
                // opcode 1: XOR
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda1), (2, 0xda460b), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0x34426dd), (5, 0x39e60d6)],
                },
                // other PC
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 4,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda10000), (2, 0xda460b), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 7,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0x34426dd), (5, 0x39e60d6)],
                },
                // other PC
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 128 + 4,
                    sp: 0xffffffff,
                    mem_writes: vec![(16, 0xda10000), (2, 0xda460b), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 128 + 7,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0x34426dd), (5, 0x39e60d6)],
                },
                // opcode 2: ADC
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec2), (4, 94404101), (6, 9454077)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 103858178), (6, 9454077)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec2), (4, 94404101), (6, 9454077)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 103858179), (6, 9454077)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec2), (4, 2950690256), (6, 1985840303)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 641563263), (6, 1985840303)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec2), (4, 2950690256), (6, 1985840303)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 641563264), (6, 1985840303)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec2), (4, 2950690256), (6, 1344277040)],
                    exp_flags: 3,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 0), (6, 1344277040)],
                },
                // opcode 3: SBC
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec3), (4, 94404101), (6, 9454077)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 84950024), (6, 9454077)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec3), (4, 94404101), (6, 9454077)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 84950023), (6, 9454077)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec3), (4, 94404101), (6, 109458493)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 4279912904), (6, 109458493)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec3), (4, 94404101), (6, 109458493)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 4279912903), (6, 109458493)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec3), (4, 94404101), (6, 94404101)],
                    exp_flags: 3,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(4, 0), (6, 94404101)],
                },
                // opcode 4: AND
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda4), (2, 0xda460b), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0x9a4002), (5, 0x39e60d6)],
                },
                // opcode 4: AND
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda4), (2, 0x101), (5, 0x39e60d6)],
                    exp_flags: 2,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0), (5, 0x39e60d6)],
                },
                // opcode 5: OR
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda5), (2, 0xda460b), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0x3de66df), (5, 0x39e60d6)],
                },
                // opcode 6: MOV [imm0],[imm1]
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda6), (2, 0xda460b), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(2, 0x39e60d6), (5, 0x39e60d6)],
                },
                // opcode 7: MOV [imm1],imm0
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda7), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(5, 2)],
                },
                // opcode 7: MOV [imm1],imm0
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xd87), (5, 0x39e60d6)],
                    exp_flags: 2,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(5, 0)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xda157), (5, 0x39e60d6)],
                    exp_flags: 0,
                    exp_pc: 5,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(5, 0b10001101)],
                },
                // opcode 8: PUSH [imm]
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd9ba01c,
                    mem_writes: vec![(0, 0xc8), (4, 830301067)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xfd9ba01b,
                    exp_mem_reads: vec![(0xfd9ba01c, 830301067), (4, 830301067)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd9ba01c,
                    mem_writes: vec![(0, 0xc8), (4, 0), (0xfd9ba01c, 830301067)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xfd9ba01b,
                    exp_mem_reads: vec![(0xfd9ba01c, 0), (4, 0)],
                },
                // opcode 9: JMP [imm]
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xb9), (3, 455212)],
                    exp_flags: 0,
                    exp_pc: 455212,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(3, 455212)],
                },
                // opcode 10: POP [imm]
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd9ba01c,
                    mem_writes: vec![(0, 0xda), (0xfd9ba01d, 389481)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xfd9ba01d,
                    exp_mem_reads: vec![(0xfd9ba01d, 389481), (5, 389481)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd9ba01c,
                    mem_writes: vec![(0, 0xda), (0xfd9ba01d, 0), (5, 389481)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xfd9ba01d,
                    exp_mem_reads: vec![(0xfd9ba01d, 0), (5, 0)],
                },
                // opcode 11: PUSH imm
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd9ba01c,
                    mem_writes: vec![(0, 0xbb)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xfd9ba01b,
                    exp_mem_reads: vec![(0xfd9ba01c, 3)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd9ba01c,
                    mem_writes: vec![(0, 0x8b), (0xfd9ba01c, 3394904)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xfd9ba01b,
                    exp_mem_reads: vec![(0xfd9ba01c, 0)],
                },
                // opcode 12: BCC imm
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec)],
                    exp_flags: 1,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xec)],
                    exp_flags: 0,
                    exp_pc: 5,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                // 5-3
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 3,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xdc000)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                // 8-6
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 5,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x93c00000)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                // opcode 13: BNE imm
                TestCase {
                    bits_bits: 5,
                    flags: 2,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xed)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xed)],
                    exp_flags: 0,
                    exp_pc: 5,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                // opcode 14: CALL imm
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 3,
                    sp: 0xfffeda35,
                    mem_writes: vec![(0, 0xfe000)],
                    exp_flags: 0,
                    exp_pc: 7,
                    exp_sp: 0xfffeda34,
                    exp_mem_reads: vec![(0xfffeda35, 5)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0xea3eda5,
                    sp: 0xfffeda35,
                    mem_writes: vec![(0x1d47db4, 0xfe00000)],
                    exp_flags: 0,
                    exp_pc: 7,
                    exp_sp: 0xfffeda34,
                    exp_mem_reads: vec![(0xfffeda35, 0xea3eda7)],
                },
                // opcode 16: ROR
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe0f), (6, 9454077)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 4727038)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe0f), (6, 9454077)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 4727038 | (1 << 31))],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe0f), (6, 58569516)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 29284758)],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe0f), (6, 58569516)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 29284758 | (1 << 31))],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe0f), (6, 1)],
                    exp_flags: 3,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 0)],
                },
                // opcode 17: LDSP
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xde349490,
                    mem_writes: vec![(0, 0xe1f), (6, 485959921)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xde349490,
                    exp_mem_reads: vec![(6, 0xde349490)],
                },
                // opcode 18: WLEN
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe2f), (6, 485959921)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 32)],
                },
                TestCase {
                    bits_bits: 4,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0xe2f), (6, 9921)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(6, 16)],
                },
                // opcode 19: RET
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 2,
                    sp: 0xe0d0a3ea,
                    mem_writes: vec![(0, 0x3f00), (0xe0d0a3eb, 1145688)],
                    exp_flags: 0,
                    exp_pc: 1145688,
                    exp_sp: 0xe0d0a3eb,
                    exp_mem_reads: vec![(0xe0d0a3eb, 1145688)],
                },
                // opcode 20: CLC
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x4f)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x4f)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 3,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x4f)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                // opcode 21: SEC
                TestCase {
                    bits_bits: 5,
                    flags: 0,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x5f)],
                    exp_flags: 1,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 2,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x5f)],
                    exp_flags: 3,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 5,
                    flags: 1,
                    pc: 0,
                    sp: 0xffffffff,
                    mem_writes: vec![(0, 0x5f)],
                    exp_flags: 1,
                    exp_pc: 2,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![],
                },
                //
                // 4-bit machine
                //
                // opcode 0: MOV [[imm]],[[imm]]
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![
                        (0, 0x0),
                        (1, 0xc),
                        (2, 0xd),
                        (4, 0xb),
                        (5, 0xa),
                        (11, 12),
                        (10, 9),
                    ],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(11, 9), (10, 9)],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![
                        (0, 0x0),
                        (1, 0xc),
                        (2, 0xd),
                        (4, 0xb),
                        (5, 0xa),
                        (11, 12),
                        (10, 0),
                    ],
                    exp_flags: 2,
                    exp_pc: 3,
                    exp_sp: 0xffffffff,
                    exp_mem_reads: vec![(11, 0), (10, 0)],
                },
                // opcode 1: XOR
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x1), (1, 0xc), (2, 0xe), (4, 14), (6, 5)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 11), (6, 5)],
                },
                // opcode 2: ADC
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x2), (1, 0xc), (2, 0xe), (4, 14), (6, 5)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 3), (6, 5)],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x2), (1, 0xc), (2, 0xe), (4, 14), (6, 5)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 4), (6, 5)],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x2), (1, 0xc), (2, 0xe), (4, 14), (6, 2)],
                    exp_flags: 3,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 0), (6, 2)],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x2), (1, 0xc), (2, 0xe), (4, 3), (6, 5)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 9), (6, 5)],
                },
                // opcode 3: SBC
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x3), (1, 0xc), (2, 0xe), (4, 14), (6, 5)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 8), (6, 5)],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x3), (1, 0xc), (2, 0xe), (4, 5), (6, 5)],
                    exp_flags: 3,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 0), (6, 5)],
                },
                // opcode 4: AND
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x4), (1, 0xc), (2, 0xe), (4, 14), (6, 5)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 4), (6, 5)],
                },
                // opcode 5: OR
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x5), (1, 0xc), (2, 0xe), (4, 3), (6, 8)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 11), (6, 8)],
                },
                // opcode 6: MOV
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x6), (1, 0xc), (2, 0xe), (4, 3), (6, 8)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 8), (6, 8)],
                },
                // opcode 7: MOV
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x7), (1, 0xc), (2, 0xe), (4, 3), (6, 8)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(4, 3), (6, 4)],
                },
                // opcode 8: PUSH [imm]
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xe,
                    mem_writes: vec![(0, 0x8), (1, 0xc), (4, 13)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xd,
                    exp_mem_reads: vec![(14, 13), (4, 13)],
                },
                // opcode 9: JMP [imm]
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0x9), (1, 0xe), (6, 0xd)],
                    exp_flags: 0,
                    exp_pc: 0xd,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(6, 0xd)],
                },
                // opcode 10: POP [imm]
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xd,
                    mem_writes: vec![(0, 0xa), (1, 0xc), (4, 13), (14, 5)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xe,
                    exp_mem_reads: vec![(4, 5), (14, 5)],
                },
                // opcode 11: PUSH [imm]
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xe,
                    mem_writes: vec![(0, 0xb), (1, 0xc), (4, 13)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xd,
                    exp_mem_reads: vec![(14, 4), (4, 13)],
                },
                // opcode 12: BCC imm
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xc), (1, 0xe)],
                    exp_flags: 1,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xc), (1, 0xe)],
                    exp_flags: 0,
                    exp_pc: 5,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                // opcode 13: BEQ imm
                TestCase {
                    bits_bits: 2,
                    flags: 2,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xd), (1, 0xe)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xd), (1, 0xe)],
                    exp_flags: 0,
                    exp_pc: 5,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                // opcode 14: CALL imm
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 3,
                    sp: 0xe,
                    mem_writes: vec![(3, 0xe), (4, 0xa)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xd,
                    exp_mem_reads: vec![(0xe, 5)],
                },
                // opcode 16: ROR
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x0), (2, 0xe), (6, 13)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(6, 6)],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x0), (2, 0xe), (6, 13)],
                    exp_flags: 1,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(6, 14)],
                },
                // opcode 17: LDSP
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xd,
                    mem_writes: vec![(0, 0xf), (1, 0x1), (2, 0xe), (6, 0xa)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xd,
                    exp_mem_reads: vec![(6, 0xd)],
                },
                // opcode 18: WLEN
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x2), (2, 0xe), (6, 0xa)],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![(6, 4)],
                },
                // opcode 19: RET
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 2,
                    sp: 0xb,
                    mem_writes: vec![(2, 0xf), (3, 0x3), (0xc, 13)],
                    exp_flags: 0,
                    exp_pc: 13,
                    exp_sp: 0xc,
                    exp_mem_reads: vec![(0xc, 13)],
                },
                // opcode 20: CLC
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x4)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x4)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 3,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x4)],
                    exp_flags: 2,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                // opcode 20: SEC
                TestCase {
                    bits_bits: 2,
                    flags: 0,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x5)],
                    exp_flags: 1,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 1,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x5)],
                    exp_flags: 1,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                TestCase {
                    bits_bits: 2,
                    flags: 3,
                    pc: 0,
                    sp: 0xf,
                    mem_writes: vec![(0, 0xf), (1, 0x5)],
                    exp_flags: 3,
                    exp_pc: 2,
                    exp_sp: 0xf,
                    exp_mem_reads: vec![],
                },
                //
                // 8-bit machine
                //
                // MOV [[imm]], [[imm]]
                TestCase {
                    bits_bits: 3,
                    flags: 0,
                    pc: 0,
                    sp: 0xee,
                    mem_writes: vec![
                        (0, 0xc0),
                        (1, 0xd),
                        (4, 0x7b),
                        (5, 0xc6),
                        (0x7b, 12),
                        (0xc6, 9),
                    ],
                    exp_flags: 0,
                    exp_pc: 3,
                    exp_sp: 0xee,
                    exp_mem_reads: vec![(0x7b, 9), (0xc6, 9)],
                },
                // opcode 8: PUSH [imm]
                TestCase {
                    bits_bits: 3,
                    flags: 0,
                    pc: 0,
                    sp: 0xfd,
                    mem_writes: vec![(0, 0xc8), (4, 0xae)],
                    exp_flags: 0,
                    exp_pc: 2,
                    exp_sp: 0xfc,
                    exp_mem_reads: vec![(0xfd, 0xae), (4, 0xae)],
                },
                // opcode 14: CALL imm
                TestCase {
                    bits_bits: 3,
                    flags: 0,
                    pc: 6,
                    sp: 0x9e,
                    mem_writes: vec![(3, 0x3e), (4, 0xc)],
                    exp_flags: 0,
                    exp_pc: 35,
                    exp_sp: 0x9d,
                    exp_mem_reads: vec![(0x9e, 9)],
                },
                // opcode 18: WLEN
                TestCase {
                    bits_bits: 3,
                    flags: 0,
                    pc: 0,
                    sp: 0xf2,
                    mem_writes: vec![(0, 0x2f), (1, 0xe6), (54, 0xda)],
                    exp_flags: 0,
                    exp_pc: 4,
                    exp_sp: 0xf2,
                    exp_mem_reads: vec![(54, 8)],
                },
                // opcode 19: RET
                TestCase {
                    bits_bits: 3,
                    flags: 0,
                    pc: 4,
                    sp: 0xdb,
                    mem_writes: vec![(2, 0x3f), (0xdc, 199)],
                    exp_flags: 0,
                    exp_pc: 199,
                    exp_sp: 0xdc,
                    exp_mem_reads: vec![(0xdc, 199)],
                },
            ]
            .into_iter()
            .enumerate()
            {
                let wlen = 1 << tc.bits_bits;
                let mut machine = machine.clone();
                machine.temp_buffer_pos = u64::try_from(tb_pos).unwrap();
                machine.temp_buffer = blabla_tb_data(
                    tb_pos,
                    tc.bits_bits,
                    tc.flags,
                    894594902,
                    9505021027,
                    tc.pc,
                    tc.sp,
                    0,
                );
                for (addr, value) in tc.mem_writes {
                    machine_write_mem_cell(&mut machine, tc.bits_bits, addr, value);
                }
                println!("TC: {} {}", tb_pos, i);
                // println!("{}", machine.clone().to_toml().unwrap());
                machine.execute();
                let out_tb_data = {
                    let mut out_tb_data = machine.temp_buffer.clone();
                    let pack0_pos = tb_pos + INT_STACK_LEN + tc.bits_bits + 1 + 3;
                    // set pack: R0, R1.
                    for bit in 0..wlen {
                        let pos = pack0_pos + 3 * bit;
                        out_tb_data[pos >> 5] &= !(1 << (pos & 31));
                        let pos = pack0_pos + 3 * bit + 1;
                        out_tb_data[pos >> 5] &= !(1 << (pos & 31));
                    }
                    out_tb_data
                };
                assert_eq!(0, machine.mem_address_pos, "{} {}", tb_pos, i);
                assert_eq!(
                    u64::try_from(tb_pos).unwrap(),
                    machine.temp_buffer_pos,
                    "{} {}",
                    tb_pos,
                    i
                );
                assert_eq!(
                    0,
                    (u128::MAX ^ bitmask128(wlen)) & u128_from_vec32(&machine.mem_address),
                    "{} {}",
                    tb_pos,
                    i
                );
                let exp_tb = blabla_tb_data(
                    tb_pos,
                    tc.bits_bits,
                    tc.exp_flags,
                    0,
                    0,
                    tc.exp_pc,
                    tc.exp_sp,
                    0,
                );
                assert_eq!(DataEq(&exp_tb), DataEq(&out_tb_data), "{} {}", tb_pos, i);
                for (j, (addr, exp_value)) in tc.exp_mem_reads.into_iter().enumerate() {
                    let value = machine_read_mem_cell(&machine, tc.bits_bits, addr);
                    assert_eq!(exp_value, value, "{} {}: {}", tb_pos, i, j);
                }
            }
        }
    }
}
//

fn main() {
    let mut args = std::env::args();
    args.next().unwrap();
    let bits_bits: usize = args
        .next()
        .expect("expected bits bits")
        .parse()
        .expect("expected bits bits");
    let optimize: bool = args
        .next()
        .unwrap_or("false".to_string())
        .parse()
        .expect("expected optimize");
    let mut builder = mi_std_sv_hbuilder_new(None, None, 1);
    blabla_cpu(&mut builder);
    let (code, labels) = builder.to_code();
    //
    let (code, labels) = if optimize {
        let (code, labels) = remove_no_impacts_many(code, (0, false), labels, 7);
        dedup_subgraphs(code, labels, Some(30), Some(8))
    } else {
        (code, labels)
    };
    //
    for (i, c) in code.iter().enumerate() {
        eprintln!("{}: {}", i, c);
    }
    for l in labels {
        eprintln!("{}: {}", l.0, l.1);
    }
    let table = to_table(code);
    let mut machine = MinInfMachine::<usize>::new_with_table(table).unwrap();
    machine.mem_address = blabla_init_data(bits_bits);
    let machine = machine.to_toml().unwrap();
    println!("{}", machine);
}
