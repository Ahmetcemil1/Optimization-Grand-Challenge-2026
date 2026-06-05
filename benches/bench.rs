use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};

use shipyard_optimizer::bench_support::make_test_blocks;
use shipyard_optimizer::yard::YardState;

fn bench_greedy(c: &mut Criterion) {
    let mut group = c.benchmark_group("greedy_ffd");
    for n in [20usize, 50, 100, 200] {
        let (blocks, cfg) = make_test_blocks(n, 42);
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| shipyard_optimizer::greedy::greedy_ffd(&blocks, &cfg));
        });
    }
    group.finish();
}

fn bench_sa(c: &mut Criterion) {
    let mut group = c.benchmark_group("simulated_annealing");
    for n in [20usize, 50] {
        let (blocks, cfg) = make_test_blocks(n, 42);
        let (sol, _) = shipyard_optimizer::greedy::greedy_ffd(&blocks, &cfg);
        group.bench_with_input(BenchmarkId::from_parameter(n), &n, |b, _| {
            b.iter(|| {
                let mut y = YardState::new(&cfg.yard);
                y.rebuild(&sol.placements, &blocks);
                shipyard_optimizer::sa::simulated_annealing(&blocks, &cfg, sol.clone(), y)
            });
        });
    }
    group.finish();
}

criterion_group!(benches, bench_greedy, bench_sa);
criterion_main!(benches);
