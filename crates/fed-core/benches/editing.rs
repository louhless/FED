use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use fed_core::Document;

fn editing(c: &mut Criterion) {
    let source = "fn main() { println!(\"hello 🌍\"); }\n".repeat(100_000);
    c.bench_function("insert_undo_in_3mb_rope", |b| {
        b.iter_batched(
            || Document::new(&source),
            |mut doc| {
                doc.set_cursor(1_000_000, false);
                doc.insert("edited");
                doc.undo();
                std::hint::black_box(doc);
            },
            BatchSize::LargeInput,
        )
    });
    let doc = Document::new(&source);
    c.bench_function("clone_3mb_rope_snapshot", |b| {
        b.iter(|| std::hint::black_box(doc.rope().clone()))
    });
}
criterion_group!(benches, editing);
criterion_main!(benches);
