//! `cratestack_core::model_sql_indexes` is what the macros emit the embedded
//! `store` module's indexes from (a macro may not depend on this tool crate,
//! ADR 0014). It must name and order every index exactly as `project` does.

use cratestack_core::model_sql_indexes;
use cratestack_migrate::project;
use cratestack_parser::parse_schema;

const SOURCE: &str = r#"
model Bank {
  id Int @id @map("bank_id")
  code String @unique @map("bank_code")
  note String? @unique
  @@map("map_bank")
}

model Deposit {
  id Int @id
  bankId Int @map("bank_ref")
  memo String @map("memo_text")
  amount Int
  bank Bank @relation(fields:[bankId],references:[id])
  @@map("map_deposit")
  @@index([amount])
  @@unique([bankId, memo], where: "memo IS NOT NULL")
  @@index([memo, amount], where: "amount > 0")
}

model Order {
  tenant String
  number Int
  email String @unique
  @@id([tenant, number])
  @@index([email])
  @@unique([tenant, email])
}
"#;

#[test]
fn model_sql_indexes_match_the_migration_projection() {
    let schema = parse_schema(SOURCE).expect("schema should parse");
    let projection = project(&schema);
    let mut checked = 0;
    for model in &schema.models {
        let expected: Vec<_> = projection.tables[&model.sql_table_name()]
            .indexes
            .iter()
            .map(|i| {
                (
                    i.name.clone(),
                    i.table.clone(),
                    i.columns.clone(),
                    i.unique,
                    i.where_predicate.clone(),
                )
            })
            .collect();
        let actual: Vec<_> = model_sql_indexes(model)
            .into_iter()
            .map(|i| (i.name, i.table, i.columns, i.unique, i.where_predicate))
            .collect();
        assert_eq!(actual, expected, "model {}", model.name);
        checked += actual.len();
    }
    assert!(checked >= 8, "the fixture exercises every index shape");
}
