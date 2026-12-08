//! 所有権・DI ルールの静的チェック回帰（ミニ KV / Map / struct 題材）。

mod support;

use support::{assert_check_err, assert_check_ok, TempNx};

#[test]
fn check_kv_probe_ok() {
    let fx = TempNx::new("kv-ownership-ok");
    fx.write(
        "kv-service.nx",
        r#"
class KvService {
  probe() {
    Kv.set("a", "1");
    Kv.set("a", "2");
    let s = Kv.get("a");
    Kv.del("a");
    return s;
  }
}
"#,
    );
    fx.write(
        "main.nx",
        r#"
import { KvService } from './kv-service.nx';
class App {
  constructor(private kv: KvService) {}
  run() {
    return this.kv.probe();
  }
}
"#,
    );
    assert_check_ok(&fx.main_path());
}

#[test]
fn check_return_instance_field_rejected() {
    let fx = TempNx::new("return-this-field");
    fx.write(
        "kv-service.nx",
        "class KvService { tag() { return 0; } }\n",
    );
    fx.write(
        "main.nx",
        r#"
import { KvService } from './kv-service.nx';
class App {
  constructor(private kv: KvService) {}
  run() {
    return this.kv;
  }
}
"#,
    );
    assert_check_err(
        &fx.main_path(),
        &["インスタンスフィールド", "this.kv", "return"],
    );
}

#[test]
fn check_return_param_struct_rejected() {
    let fx = TempNx::new("return-param-struct");
    fx.write(
        "point.nx",
        r#"
struct Point {
  x: double;
  y: double;
}
"#,
    );
    fx.write(
        "geo.nx",
        r#"
import { Point } from './point.nx';
class Geo {
  steal(p: Point) {
    return p;
  }
}
"#,
    );
    fx.write(
        "main.nx",
        r#"
import { Geo } from './geo.nx';
class App {
  constructor(private geo: Geo) {}
  run() { return 0; }
}
"#,
    );
    assert_check_err(&fx.main_path(), &["引数 `p`", "return"]);
}

#[test]
fn check_use_after_move_non_copy_local() {
    let fx = TempNx::new("use-after-move");
    fx.write(
        "svc.nx",
        r#"
class Svc {
  bad() {
    let m = new Map<string, string> { };
    return m;
    m.setString("a", "1");
    return 0.0;
  }
}
"#,
    );
    fx.write(
        "main.nx",
        r#"
import { Svc } from './svc.nx';
class App { constructor(private s: Svc) {} run() { return 0; } }
"#,
    );
    assert_check_err(&fx.main_path(), &["移動済み", "`m`"]);
}

#[test]
fn check_param_struct_pass_then_use_ok() {
    let fx = TempNx::new("param-struct-still-usable");
    fx.write(
        "point.nx",
        r#"
struct Point {
  x: double;
  y: double;
}
"#,
    );
    fx.write(
        "geo.nx",
        r#"
import { Point } from './point.nx';
class Geo {
  lengthSq(p: Point) {
    return p.x * p.x + p.y * p.y;
  }
}
"#,
    );
    fx.write(
        "main.nx",
        r#"
import { Point } from './point.nx';
import { Geo } from './geo.nx';
class App {
  constructor(private geo: Geo) {}
  run() {
    let p = new Point { x: 3.0, y: 4.0 };
    let a = this.geo.lengthSq(p);
    let b = this.geo.lengthSq(p);
    return a + b;
  }
}
"#,
    );
    assert_check_ok(&fx.main_path());
}