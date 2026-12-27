//! The migrations of the integration tests of Go (`migrations_test.go`).

#![allow(dead_code, reason = "not every test file uses everything")]

use rustpackx_migration::{Error, Migration, Migrator, Result, Schema};

pub const CREATE_USERS: &str = "20240101000001_create_users_table";
pub const CREATE_POSTS: &str = "20240101000002_create_posts_table";
pub const ADD_BIO: &str = "20240101000003_add_bio_to_users_table";
pub const ALTER_USERS: &str = "20240101000008_alter_users_columns";

/// Writes a migration without the lines that are always the same.
#[macro_export]
macro_rules! migration {
    ($name:ident, |$up:ident| $up_code:expr, |$down:ident| $down_code:expr) => {
        #[doc = "A migration of the tests."]
        pub struct $name;

        impl rustpackx_migration::Migration for $name {
            async fn up(
                &self,
                $up: &mut rustpackx_migration::Schema<'_>,
            ) -> rustpackx_migration::Result<()> {
                $up_code
            }

            async fn down(
                &self,
                $down: &mut rustpackx_migration::Schema<'_>,
            ) -> rustpackx_migration::Result<()> {
                $down_code
            }
        }
    };
}

/// A migration that only runs SQL.
#[derive(Clone, Default)]
pub struct Sql {
    pub up: Vec<String>,
    pub down: Vec<String>,
    pub without_transaction: bool,
}

pub fn sql(up: &[&str], down: &[&str]) -> Sql {
    let texts = |list: &[&str]| list.iter().map(|sql| (*sql).to_owned()).collect();
    Sql {
        up: texts(up),
        down: texts(down),
        without_transaction: false,
    }
}

impl Migration for Sql {
    async fn up(&self, s: &mut Schema<'_>) -> Result<()> {
        for sql in &self.up {
            s.raw_exec(sql).await?;
        }
        Ok(())
    }

    async fn down(&self, s: &mut Schema<'_>) -> Result<()> {
        for sql in &self.down {
            s.raw_exec(sql).await?;
        }
        Ok(())
    }

    fn disable_transaction(&self) -> bool {
        self.without_transaction
    }
}

migration!(
    CreateUsers,
    |s| s
        .create("users", |bp| {
            bp.id();
            bp.string("name", 100);
            bp.string("email", 191);
            bp.unique_index(["email"]);
            bp.index(["name"]);
        })
        .await,
    |s| s.drop_if_exists("users").await
);

migration!(
    CreatePosts,
    |s| s
        .create("posts", |bp| {
            bp.id();
            bp.big_integer("user_id").unsigned();
            bp.string("title", 200);
            bp.foreign("user_id")
                .references("id")
                .on("users")
                .on_delete_action("CASCADE");
        })
        .await,
    |s| s.drop_if_exists("posts").await
);

// Uses `has_column` on the connection of the migration, before and after the change.
migration!(
    AddBio,
    |s| {
        if s.has_column("users", "bio").await? {
            return Err(Error::other("users.bio exists before the migration"));
        }
        s.alter("users", |bp| _ = bp.text("bio").nullable()).await?;
        if !s.has_column("users", "bio").await? {
            return Err(Error::other("users.bio does not exist after the change"));
        }
        Ok(())
    },
    |s| s.alter("users", |bp| bp.drop_column("bio")).await
);

migration!(
    AlterUsers,
    |s| {
        let tables = [s.has_table("users").await?, s.has_table("missing").await?];
        s.alter("users", |bp| _ = bp.string("nickname", 50).nullable())
            .await?;
        let added = s.has_column("users", "nickname").await?;
        s.alter("users", |bp| bp.rename_column("nickname", "handle"))
            .await?;
        let renamed = [
            s.has_column("users", "nickname").await?,
            s.has_column("users", "handle").await?,
        ];
        if tables != [true, false] || !added || renamed != [false, true] {
            let answers = format!("{tables:?}, {added}, {renamed:?}");
            return Err(Error::other(answers));
        }
        Ok(())
    },
    |s| s.alter("users", |bp| bp.drop_column("handle")).await
);

/// Registers migrations of this file by their name.
pub fn register(migrator: &mut Migrator, names: &[&str]) {
    for &name in names {
        let registered = match name {
            CREATE_USERS => migrator.register(name, CreateUsers),
            CREATE_POSTS => migrator.register(name, CreatePosts),
            ADD_BIO => migrator.register(name, AddBio),
            ALTER_USERS => migrator.register(name, AlterUsers),
            _ => panic!("there is no migration {name:?}"),
        };
        registered.expect(name);
    }
}

/// What the tracking table should have.
pub fn rows(rows: &[(&str, i64)]) -> Vec<(String, i64)> {
    rows.iter()
        .map(|&(name, batch)| (name.to_owned(), batch))
        .collect()
}
