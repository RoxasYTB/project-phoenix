use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

type R<T> = Result<T, Error>;

fn bad(what: &str) -> Error {
    Error(format!("tflite: {what}"))
}

struct Fb<'a>(&'a [u8]);

#[derive(Clone, Copy)]
struct Table(usize);

impl<'a> Fb<'a> {
    fn u8_at(&self, o: usize) -> R<u8> {
        self.0.get(o).copied().ok_or_else(|| bad("truncated"))
    }
    fn u16_at(&self, o: usize) -> R<u16> {
        let b = self.0.get(o..o + 2).ok_or_else(|| bad("truncated"))?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32_at(&self, o: usize) -> R<u32> {
        let b = self.0.get(o..o + 4).ok_or_else(|| bad("truncated"))?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32_at(&self, o: usize) -> R<i32> {
        Ok(self.u32_at(o)? as i32)
    }
    fn deref(&self, o: usize) -> R<usize> {
        Ok(o + self.u32_at(o)? as usize)
    }
    fn root(&self) -> R<Table> {
        Ok(Table(self.deref(0)?))
    }
    fn field(&self, t: Table, i: usize) -> R<Option<usize>> {
        let vt = (t.0 as i64 - i64::from(self.i32_at(t.0)?)) as usize;
        let len = self.u16_at(vt)? as usize;
        if 4 + 2 * i >= len {
            return Ok(None);
        }
        let off = self.u16_at(vt + 4 + 2 * i)? as usize;
        Ok((off != 0).then_some(t.0 + off))
    }
    fn table(&self, t: Table, i: usize) -> R<Option<Table>> {
        self.field(t, i)?.map(|o| self.deref(o).map(Table)).transpose()
    }
    fn vector(&self, t: Table, i: usize) -> R<(usize, usize)> {
        match self.field(t, i)? {
            Some(o) => {
                let p = self.deref(o)?;
                Ok((p + 4, self.u32_at(p)? as usize))
            }
            None => Ok((0, 0)),
        }
    }
    fn tables(&self, t: Table, i: usize) -> R<Vec<Table>> {
        let (p, n) = self.vector(t, i)?;
        (0..n).map(|k| self.deref(p + 4 * k).map(Table)).collect()
    }
    fn ints(&self, t: Table, i: usize) -> R<Vec<i32>> {
        let (p, n) = self.vector(t, i)?;
        (0..n).map(|k| self.i32_at(p + 4 * k)).collect()
    }
    fn bytes(&self, t: Table, i: usize) -> R<&'a [u8]> {
        let (p, n) = self.vector(t, i)?;
        self.0.get(p..p + n).ok_or_else(|| bad("truncated vector"))
    }
    fn string(&self, t: Table, i: usize) -> R<String> {
        Ok(String::from_utf8_lossy(self.bytes(t, i)?).into_owned())
    }
    fn scalar_u32(&self, t: Table, i: usize, default: u32) -> R<u32> {
        self.field(t, i)?.map_or(Ok(default), |o| self.u32_at(o))
    }
    fn scalar_i32(&self, t: Table, i: usize, default: i32) -> R<i32> {
        self.field(t, i)?.map_or(Ok(default), |o| self.i32_at(o))
    }
    fn scalar_u8(&self, t: Table, i: usize, default: u8) -> R<u8> {
        self.field(t, i)?.map_or(Ok(default), |o| self.u8_at(o))
    }
}

pub fn f16_to_f32(h: u16) -> f32 {
    let sign = u32::from(h >> 15) << 31;
    let exp = u32::from((h >> 10) & 0x1f);
    let man = u32::from(h & 0x3ff);
    let bits = match (exp, man) {
        (0, 0) => sign,
        (0, m) => {
            let shift = m.leading_zeros() - 21;
            sign | ((113 - shift) << 23) | (((m << shift) & 0x3ff) << 13)
        }
        (0x1f, m) => sign | 0x7f80_0000 | (m << 13),
        (e, m) => sign | ((e + 112) << 23) | (m << 13),
    };
    f32::from_bits(bits)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    None,
    Relu,
    Relu6,
}

fn act(code: u8) -> R<Act> {
    match code {
        0 => Ok(Act::None),
        1 => Ok(Act::Relu),
        3 => Ok(Act::Relu6),
        c => Err(bad(&format!("unsupported activation {c}"))),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub h: usize,
    pub w: usize,
    pub c: usize,
}

impl Shape {
    pub fn len(&self) -> usize {
        self.h * self.w * self.c
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Debug, Clone)]
enum Op {
    Conv { x: usize, w: usize, b: usize, y: usize, stride: (usize, usize), same: bool, act: Act, k: (usize, usize) },
    DwConv { x: usize, w: usize, b: usize, y: usize, stride: (usize, usize), same: bool, act: Act, k: (usize, usize) },
    Add { a: usize, b: usize, y: usize, act: Act },
    Mul { a: usize, b: usize, y: usize, act: Act },
    Relu { x: usize, y: usize },
    Relu6 { x: usize, y: usize },
    HardSwish { x: usize, y: usize },
    Logistic { x: usize, y: usize },
    GlobalMean { x: usize, y: usize },
    Resize { x: usize, y: usize },
    Deconv { x: usize, w: usize, b: usize, y: usize, stride: (usize, usize), k: (usize, usize) },
}

impl Op {
    fn inputs(&self) -> Vec<usize> {
        match *self {
            Op::Conv { x, w, b, .. } | Op::DwConv { x, w, b, .. } | Op::Deconv { x, w, b, .. } => vec![x, w, b],
            Op::Add { a, b, .. } | Op::Mul { a, b, .. } => vec![a, b],
            Op::Relu { x, .. } | Op::Relu6 { x, .. } | Op::HardSwish { x, .. } | Op::Logistic { x, .. } | Op::GlobalMean { x, .. } | Op::Resize { x, .. } => vec![x],
        }
    }
    fn output(&self) -> usize {
        match *self {
            Op::Conv { y, .. }
            | Op::DwConv { y, .. }
            | Op::Deconv { y, .. }
            | Op::Add { y, .. }
            | Op::Mul { y, .. }
            | Op::Relu { y, .. }
            | Op::Relu6 { y, .. }
            | Op::HardSwish { y, .. }
            | Op::Logistic { y, .. }
            | Op::GlobalMean { y, .. }
            | Op::Resize { y, .. } => y,
        }
    }
}

pub struct Model {
    shapes: Vec<Shape>,
    consts: HashMap<usize, Vec<f32>>,
    ops: Vec<Op>,
    slot_of: Vec<usize>,
    slots: Vec<Vec<f32>>,
    input: usize,
    output: usize,
}

fn shape4(dims: &[i32]) -> Shape {
    let d: Vec<usize> = dims.iter().map(|&v| v.max(0) as usize).collect();
    match d.as_slice() {
        [n, h, w, c] => Shape { h: n * h, w: *w, c: *c },
        [h, w, c] => Shape { h: *h, w: *w, c: *c },
        [w, c] => Shape { h: 1, w: *w, c: *c },
        [c] => Shape { h: 1, w: 1, c: *c },
        _ => Shape { h: 1, w: 1, c: 1 },
    }
}

const ADD: i32 = 0;
const AVERAGE_POOL_2D: i32 = 1;
const CONV_2D: i32 = 3;
const DEPTHWISE_CONV_2D: i32 = 4;
const DEQUANTIZE: i32 = 6;
const LOGISTIC: i32 = 14;
const MUL: i32 = 18;
const RELU: i32 = 19;
const RELU6: i32 = 21;
const RESIZE_BILINEAR: i32 = 23;
const CUSTOM: i32 = 32;
const MEAN: i32 = 40;
const HARD_SWISH: i32 = 117;

impl Model {
    pub fn parse(data: &[u8]) -> R<Self> {
        let fb = Fb(data);
        let root = fb.root()?;
        let mut codes = Vec::new();
        for oc in fb.tables(root, 1)? {
            let deprecated = i32::from(fb.scalar_u8(oc, 0, 0)? as i8);
            let builtin = fb.scalar_i32(oc, 3, 0)?;
            let custom = if fb.field(oc, 1)?.is_some() { Some(fb.string(oc, 1)?) } else { None };
            codes.push((deprecated.max(builtin), custom));
        }
        let buffers = fb.tables(root, 4)?;
        let graph = *fb.tables(root, 2)?.first().ok_or_else(|| bad("no subgraph"))?;
        let tensors = fb.tables(graph, 0)?;
        let mut shapes = Vec::with_capacity(tensors.len());
        let mut dims: Vec<Vec<usize>> = Vec::with_capacity(tensors.len());
        let mut raw: HashMap<usize, (u8, &[u8])> = HashMap::new();
        for (i, t) in tensors.iter().enumerate() {
            let d = fb.ints(*t, 0)?;
            shapes.push(shape4(&d));
            dims.push(d.iter().map(|&v| v.max(0) as usize).collect());
            let kind = fb.scalar_u8(*t, 1, 0)?;
            let buf = fb.scalar_u32(*t, 2, 0)? as usize;
            if buf != 0
                && let Some(b) = buffers.get(buf)
            {
                let bytes = fb.bytes(*b, 0)?;
                if !bytes.is_empty() {
                    raw.insert(i, (kind, bytes));
                }
            }
        }
        let decode = |kind: u8, bytes: &[u8]| -> R<Vec<f32>> {
            match kind {
                0 => Ok(bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()),
                1 => Ok(bytes.chunks_exact(2).map(|c| f16_to_f32(u16::from_le_bytes([c[0], c[1]]))).collect()),
                k => Err(bad(&format!("unsupported constant type {k}"))),
            }
        };
        let mut consts: HashMap<usize, Vec<f32>> = HashMap::new();
        let inputs = fb.ints(graph, 1)?;
        let outputs = fb.ints(graph, 2)?;
        let input = *inputs.first().ok_or_else(|| bad("no input"))? as usize;
        let output = *outputs.first().ok_or_else(|| bad("no output"))? as usize;
        let mut ops = Vec::new();
        for op in fb.tables(graph, 3)? {
            let code_index = fb.scalar_u32(op, 0, 0)? as usize;
            let (code, custom) = codes.get(code_index).cloned().ok_or_else(|| bad("bad opcode index"))?;
            let ins: Vec<usize> = fb.ints(op, 1)?.into_iter().map(|v| v.max(0) as usize).collect();
            let outs: Vec<usize> = fb.ints(op, 2)?.into_iter().map(|v| v.max(0) as usize).collect();
            let y = *outs.first().ok_or_else(|| bad("op without output"))?;
            let arg = |k: usize| ins.get(k).copied().ok_or_else(|| bad("missing operand"));
            let opts = fb.table(op, 4)?;
            let o_i32 = |i: usize, d: i32| opts.map_or(Ok(d), |t| fb.scalar_i32(t, i, d));
            let o_u8 = |i: usize, d: u8| opts.map_or(Ok(d), |t| fb.scalar_u8(t, i, d));
            let kernel = |w: usize| match dims[w].as_slice() {
                [_, kh, kw, _] => (*kh, *kw),
                _ => (1, 1),
            };
            match code {
                DEQUANTIZE => {
                    let x = arg(0)?;
                    let (kind, bytes) = raw.get(&x).copied().ok_or_else(|| bad("dequantize of a non-constant"))?;
                    consts.insert(y, decode(kind, bytes)?);
                }
                CONV_2D => {
                    if o_i32(4, 1)? != 1 || o_i32(5, 1)? != 1 {
                        return Err(bad("dilated convolution"));
                    }
                    let w = arg(1)?;
                    ops.push(Op::Conv {
                        x: arg(0)?,
                        w,
                        b: arg(2)?,
                        y,
                        same: o_u8(0, 0)? == 0,
                        stride: (o_i32(2, 1)?.max(1) as usize, o_i32(1, 1)?.max(1) as usize),
                        act: act(o_u8(3, 0)?)?,
                        k: kernel(w),
                    });
                }
                DEPTHWISE_CONV_2D => {
                    if o_i32(3, 1)? != 1 || o_i32(5, 1)? != 1 || o_i32(6, 1)? != 1 {
                        return Err(bad("depth multiplier or dilation"));
                    }
                    let w = arg(1)?;
                    ops.push(Op::DwConv {
                        x: arg(0)?,
                        w,
                        b: arg(2)?,
                        y,
                        same: o_u8(0, 0)? == 0,
                        stride: (o_i32(2, 1)?.max(1) as usize, o_i32(1, 1)?.max(1) as usize),
                        act: act(o_u8(4, 0)?)?,
                        k: kernel(w),
                    });
                }
                ADD => ops.push(Op::Add { a: arg(0)?, b: arg(1)?, y, act: act(o_u8(0, 0)?)? }),
                MUL => ops.push(Op::Mul { a: arg(0)?, b: arg(1)?, y, act: act(o_u8(0, 0)?)? }),
                RELU => ops.push(Op::Relu { x: arg(0)?, y }),
                RELU6 => ops.push(Op::Relu6 { x: arg(0)?, y }),
                HARD_SWISH => ops.push(Op::HardSwish { x: arg(0)?, y }),
                LOGISTIC => ops.push(Op::Logistic { x: arg(0)?, y }),
                MEAN | AVERAGE_POOL_2D => {
                    if shapes[y].h * shapes[y].w != 1 {
                        return Err(bad("only global pooling is supported"));
                    }
                    ops.push(Op::GlobalMean { x: arg(0)?, y });
                }
                RESIZE_BILINEAR => {
                    if o_u8(2, 0)? != 0 || o_u8(3, 0)? == 0 {
                        return Err(bad("resize mode"));
                    }
                    ops.push(Op::Resize { x: arg(0)?, y });
                }
                CUSTOM if custom.as_deref() == Some("Convolution2DTransposeBias") => {
                    let raw_opts = fb.bytes(op, 5)?;
                    let word = |k: usize| raw_opts.get(4 * k..4 * k + 4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]));
                    let (sw, sh) = (word(1).unwrap_or(2).max(1) as usize, word(2).unwrap_or(2).max(1) as usize);
                    let w = arg(1)?;
                    ops.push(Op::Deconv { x: arg(0)?, w, b: arg(2)?, y, stride: (sh, sw), k: kernel(w) });
                }
                other => return Err(bad(&format!("unsupported operator {other} {custom:?}"))),
            }
        }
        for op in &ops {
            for i in op.inputs() {
                if i != input && !consts.contains_key(&i) && !ops.iter().any(|o| o.output() == i) {
                    if let Some((kind, bytes)) = raw.get(&i) {
                        consts.insert(i, decode(*kind, bytes)?);
                    } else {
                        return Err(bad("operand without a producer"));
                    }
                }
            }
        }
        for op in &ops {
            if let Op::Conv { w, k, .. } | Op::Deconv { w, k, .. } = *op {
                let (o, ic) = match dims[w].as_slice() {
                    [o, _, _, i] => (*o, *i),
                    _ => return Err(bad("weight rank")),
                };
                let src = consts.get(&w).ok_or_else(|| bad("weights"))?;
                if src.len() != o * k.0 * k.1 * ic {
                    return Err(bad("weight size"));
                }
                let mut t = vec![0f32; src.len()];
                for oc in 0..o {
                    for ky in 0..k.0 {
                        for kx in 0..k.1 {
                            for c in 0..ic {
                                t[((ky * k.1 + kx) * ic + c) * o + oc] = src[((oc * k.0 + ky) * k.1 + kx) * ic + c];
                            }
                        }
                    }
                }
                consts.insert(w, t);
            }
        }
        let mut last_use: HashMap<usize, usize> = HashMap::new();
        for (i, op) in ops.iter().enumerate() {
            for t in op.inputs() {
                last_use.insert(t, i);
            }
        }
        let mut slot_of = vec![usize::MAX; shapes.len()];
        let mut sizes: Vec<usize> = Vec::new();
        let mut free: Vec<usize> = Vec::new();
        slot_of[input] = take_slot(shapes[input].len(), &mut sizes, &mut free);
        for (i, op) in ops.iter().enumerate() {
            let y = op.output();
            slot_of[y] = take_slot(shapes[y].len(), &mut sizes, &mut free);
            for t in op.inputs() {
                let slot = slot_of[t];
                if t != output && !consts.contains_key(&t) && last_use.get(&t) == Some(&i) && slot != usize::MAX && !free.contains(&slot) && slot != slot_of[y] {
                    free.push(slot);
                }
            }
        }
        if slot_of[output] == usize::MAX {
            return Err(bad("output is never produced"));
        }
        let slots = sizes.iter().map(|&n| vec![0f32; n]).collect();
        Ok(Self { shapes, consts, ops, slot_of, slots, input, output })
    }

    pub fn input_shape(&self) -> Shape {
        self.shapes[self.input]
    }

    pub fn output_shape(&self) -> Shape {
        self.shapes[self.output]
    }

    pub fn input_mut(&mut self) -> &mut [f32] {
        let n = self.shapes[self.input].len();
        &mut self.slots[self.slot_of[self.input]][..n]
    }

    pub fn output(&self) -> &[f32] {
        let n = self.shapes[self.output].len();
        &self.slots[self.slot_of[self.output]][..n]
    }

    pub fn resident_bytes(&self) -> usize {
        4 * (self.slots.iter().map(Vec::len).sum::<usize>() + self.consts.values().map(Vec::len).sum::<usize>())
    }

    pub fn run(&mut self) {
        for i in 0..self.ops.len() {
            let op = self.ops[i].clone();
            let y = op.output();
            let ys = self.slot_of[y];
            let mut out = std::mem::take(&mut self.slots[ys]);
            {
                let get = |t| tensor(&self.consts, &self.slots, &self.slot_of, &self.shapes, t);
                let sy = self.shapes[y];
                let dst = &mut out[..sy.len()];
                match op {
                    Op::Conv { x, w, b, stride, same, act: a, k, .. } => conv(get(x), self.shapes[x], get(w), get(b), dst, sy, k, stride, same, a),
                    Op::DwConv { x, w, b, stride, same, act: a, k, .. } => dwconv(get(x), self.shapes[x], get(w), get(b), dst, sy, k, stride, same, a),
                    Op::Deconv { x, w, b, stride, k, .. } => deconv(get(x), self.shapes[x], get(w), get(b), dst, sy, k, stride),
                    Op::Add { a, b, act: f, .. } => binary(get(a), get(b), dst, sy.c, f, |p, q| p + q),
                    Op::Mul { a, b, act: f, .. } => binary(get(a), get(b), dst, sy.c, f, |p, q| p * q),
                    Op::Relu { x, .. } => map(get(x), dst, |v| v.max(0.0)),
                    Op::Relu6 { x, .. } => map(get(x), dst, |v| v.clamp(0.0, 6.0)),
                    Op::HardSwish { x, .. } => map(get(x), dst, |v| v * (v + 3.0).clamp(0.0, 6.0) / 6.0),
                    Op::Logistic { x, .. } => map(get(x), dst, |v| 1.0 / (1.0 + (-v).exp())),
                    Op::GlobalMean { x, .. } => mean(get(x), self.shapes[x], dst),
                    Op::Resize { x, .. } => resize(get(x), self.shapes[x], dst, sy),
                }
            }
            self.slots[ys] = out;
        }
    }
}

fn take_slot(len: usize, sizes: &mut Vec<usize>, free: &mut Vec<usize>) -> usize {
    if let Some(pos) = free.iter().position(|&s| sizes[s] >= len) {
        return free.swap_remove(pos);
    }
    if let Some(pos) = free.iter().enumerate().max_by_key(|(_, s)| sizes[**s]).map(|(p, _)| p) {
        let s = free.swap_remove(pos);
        sizes[s] = len;
        return s;
    }
    sizes.push(len);
    sizes.len() - 1
}

fn tensor<'a>(consts: &'a HashMap<usize, Vec<f32>>, slots: &'a [Vec<f32>], slot_of: &[usize], shapes: &[Shape], t: usize) -> &'a [f32] {
    match consts.get(&t) {
        Some(c) => c,
        None => &slots[slot_of[t]][..shapes[t].len()],
    }
}

fn fused(v: f32, a: Act) -> f32 {
    match a {
        Act::None => v,
        Act::Relu => v.max(0.0),
        Act::Relu6 => v.clamp(0.0, 6.0),
    }
}

fn pad_before(input: usize, output: usize, k: usize, stride: usize, same: bool) -> isize {
    if !same {
        return 0;
    }
    let total = ((output.saturating_sub(1)) * stride + k).saturating_sub(input);
    (total / 2) as isize
}

#[allow(clippy::too_many_arguments)]
fn conv(x: &[f32], sx: Shape, w: &[f32], b: &[f32], y: &mut [f32], sy: Shape, k: (usize, usize), stride: (usize, usize), same: bool, a: Act) {
    let (pt, pl) = (pad_before(sx.h, sy.h, k.0, stride.0, same), pad_before(sx.w, sy.w, k.1, stride.1, same));
    let (ic, oc) = (sx.c, sy.c);
    for oy in 0..sy.h {
        for ox in 0..sy.w {
            let acc = &mut y[(oy * sy.w + ox) * oc..(oy * sy.w + ox + 1) * oc];
            acc.copy_from_slice(&b[..oc]);
            for ky in 0..k.0 {
                let iy = (oy * stride.0) as isize + ky as isize - pt;
                if iy < 0 || iy as usize >= sx.h {
                    continue;
                }
                for kx in 0..k.1 {
                    let ix = (ox * stride.1) as isize + kx as isize - pl;
                    if ix < 0 || ix as usize >= sx.w {
                        continue;
                    }
                    let px = &x[(iy as usize * sx.w + ix as usize) * ic..][..ic];
                    let wk = &w[(ky * k.1 + kx) * ic * oc..][..ic * oc];
                    for (c, &v) in px.iter().enumerate() {
                        let row = &wk[c * oc..(c + 1) * oc];
                        for (o, &wv) in acc.iter_mut().zip(row) {
                            *o += v * wv;
                        }
                    }
                }
            }
            if a != Act::None {
                acc.iter_mut().for_each(|v| *v = fused(*v, a));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dwconv(x: &[f32], sx: Shape, w: &[f32], b: &[f32], y: &mut [f32], sy: Shape, k: (usize, usize), stride: (usize, usize), same: bool, a: Act) {
    let (pt, pl) = (pad_before(sx.h, sy.h, k.0, stride.0, same), pad_before(sx.w, sy.w, k.1, stride.1, same));
    let c = sx.c;
    for oy in 0..sy.h {
        for ox in 0..sy.w {
            let acc = &mut y[(oy * sy.w + ox) * c..(oy * sy.w + ox + 1) * c];
            acc.copy_from_slice(&b[..c]);
            for ky in 0..k.0 {
                let iy = (oy * stride.0) as isize + ky as isize - pt;
                if iy < 0 || iy as usize >= sx.h {
                    continue;
                }
                for kx in 0..k.1 {
                    let ix = (ox * stride.1) as isize + kx as isize - pl;
                    if ix < 0 || ix as usize >= sx.w {
                        continue;
                    }
                    let px = &x[(iy as usize * sx.w + ix as usize) * c..][..c];
                    let wk = &w[(ky * k.1 + kx) * c..][..c];
                    for ((o, &v), &wv) in acc.iter_mut().zip(px).zip(wk) {
                        *o += v * wv;
                    }
                }
            }
            if a != Act::None {
                acc.iter_mut().for_each(|v| *v = fused(*v, a));
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn deconv(x: &[f32], sx: Shape, w: &[f32], b: &[f32], y: &mut [f32], sy: Shape, k: (usize, usize), stride: (usize, usize)) {
    let (ic, oc) = (sx.c, sy.c);
    let (pt, pl) = (((sx.h - 1) * stride.0 + k.0).saturating_sub(sy.h) / 2, ((sx.w - 1) * stride.1 + k.1).saturating_sub(sy.w) / 2);
    for p in y.chunks_exact_mut(oc) {
        p.copy_from_slice(&b[..oc]);
    }
    for iy in 0..sx.h {
        for ix in 0..sx.w {
            let px = &x[(iy * sx.w + ix) * ic..][..ic];
            for ky in 0..k.0 {
                let oy = (iy * stride.0 + ky) as isize - pt as isize;
                if oy < 0 || oy as usize >= sy.h {
                    continue;
                }
                for kx in 0..k.1 {
                    let ox = (ix * stride.1 + kx) as isize - pl as isize;
                    if ox < 0 || ox as usize >= sy.w {
                        continue;
                    }
                    let acc = &mut y[(oy as usize * sy.w + ox as usize) * oc..][..oc];
                    let wk = &w[(ky * k.1 + kx) * ic * oc..][..ic * oc];
                    for (c, &v) in px.iter().enumerate() {
                        for (o, &wv) in acc.iter_mut().zip(&wk[c * oc..(c + 1) * oc]) {
                            *o += v * wv;
                        }
                    }
                }
            }
        }
    }
}

fn binary(a: &[f32], b: &[f32], y: &mut [f32], c: usize, f: Act, op: impl Fn(f32, f32) -> f32) {
    if a.len() == b.len() {
        for ((o, &p), &q) in y.iter_mut().zip(a).zip(b) {
            *o = fused(op(p, q), f);
        }
        return;
    }
    let (big, small, swap) = if a.len() >= b.len() { (a, b, false) } else { (b, a, true) };
    let n = small.len().max(1);
    if n == c {
        for (row_o, row_a) in y.chunks_exact_mut(c).zip(big.chunks_exact(c)) {
            for ((o, &p), &q) in row_o.iter_mut().zip(row_a).zip(small) {
                *o = fused(if swap { op(q, p) } else { op(p, q) }, f);
            }
        }
    } else {
        let s = small.first().copied().unwrap_or(0.0);
        for (o, &p) in y.iter_mut().zip(big) {
            *o = fused(if swap { op(s, p) } else { op(p, s) }, f);
        }
    }
}

fn map(x: &[f32], y: &mut [f32], f: impl Fn(f32) -> f32) {
    for (o, &v) in y.iter_mut().zip(x) {
        *o = f(v);
    }
}

fn mean(x: &[f32], sx: Shape, y: &mut [f32]) {
    y.fill(0.0);
    for px in x.chunks_exact(sx.c) {
        for (o, &v) in y.iter_mut().zip(px) {
            *o += v;
        }
    }
    let n = (sx.h * sx.w).max(1) as f32;
    y.iter_mut().for_each(|v| *v /= n);
}

fn axis(out: usize, size_in: usize, size_out: usize) -> (usize, usize, f32) {
    let scale = size_in as f32 / size_out as f32;
    let src = ((out as f32 + 0.5) * scale - 0.5).max(0.0);
    let lo = (src.floor() as usize).min(size_in - 1);
    let hi = (lo + 1).min(size_in - 1);
    (lo, hi, src - lo as f32)
}

fn resize(x: &[f32], sx: Shape, y: &mut [f32], sy: Shape) {
    let c = sx.c;
    let cols: Vec<(usize, usize, f32)> = (0..sy.w).map(|ox| axis(ox, sx.w, sy.w)).collect();
    for oy in 0..sy.h {
        let (y0, y1, fy) = axis(oy, sx.h, sy.h);
        for (ox, &(x0, x1, fx)) in cols.iter().enumerate() {
            let o = &mut y[(oy * sy.w + ox) * c..][..c];
            let p00 = &x[(y0 * sx.w + x0) * c..][..c];
            let p01 = &x[(y0 * sx.w + x1) * c..][..c];
            let p10 = &x[(y1 * sx.w + x0) * c..][..c];
            let p11 = &x[(y1 * sx.w + x1) * c..][..c];
            for ((((o, &a), &b), &c0), &d) in o.iter_mut().zip(p00).zip(p01).zip(p10).zip(p11) {
                let top = a + (b - a) * fx;
                let bottom = c0 + (d - c0) * fx;
                *o = top + (bottom - top) * fy;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_floats_decode() {
        assert_eq!(f16_to_f32(0x3c00), 1.0);
        assert_eq!(f16_to_f32(0xc000), -2.0);
        assert_eq!(f16_to_f32(0x3555), 0.333_251_95);
        assert_eq!(f16_to_f32(0x0001), 5.960_464_5e-8);
        assert_eq!(f16_to_f32(0x0000), 0.0);
    }

    #[test]
    fn same_padding_conv_with_stride_two_matches_a_hand_count() {
        let sx = Shape { h: 3, w: 3, c: 1 };
        let x: Vec<f32> = (1..=9).map(|v| v as f32).collect();
        let w = vec![1.0; 9];
        let sy = Shape { h: 2, w: 2, c: 1 };
        let mut y = vec![0.0; 4];
        conv(&x, sx, &w, &[0.0], &mut y, sy, (3, 3), (2, 2), true, Act::None);
        assert_eq!(y, vec![12.0, 16.0, 24.0, 28.0]);
    }

    #[test]
    fn half_pixel_resize_doubles_with_edge_clamp() {
        let sx = Shape { h: 1, w: 2, c: 1 };
        let sy = Shape { h: 1, w: 4, c: 1 };
        let mut y = vec![0.0; 4];
        resize(&[0.0, 4.0], sx, &mut y, sy);
        assert_eq!(y, vec![0.0, 1.0, 3.0, 4.0]);
    }

    #[test]
    fn transpose_conv_scatters_each_pixel_to_a_block() {
        let sx = Shape { h: 1, w: 1, c: 2 };
        let sy = Shape { h: 2, w: 2, c: 1 };
        let w = vec![1.0, 10.0, 2.0, 20.0, 3.0, 30.0, 4.0, 40.0];
        let mut y = vec![0.0; 4];
        deconv(&[1.0, 0.5], sx, &w, &[0.25], &mut y, sy, (2, 2), (2, 2));
        assert_eq!(y, vec![6.25, 12.25, 18.25, 24.25]);
    }

    #[test]
    fn channel_broadcast_multiplies_every_pixel() {
        let mut y = vec![0.0; 4];
        binary(&[1.0, 2.0, 3.0, 4.0], &[10.0, 100.0], &mut y, 2, Act::None, |p, q| p * q);
        assert_eq!(y, vec![10.0, 200.0, 30.0, 400.0]);
    }
}
