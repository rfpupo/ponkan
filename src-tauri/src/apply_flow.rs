//! Apply orchestration: backend boundaries can be exercised without a Riot session.
use std::future::Future;
type R<T> = Result<T, String>;

pub(crate) trait Backend: Sync {
    fn emergency_backup(&self, before: &str) -> R<()>;
    fn game_closed(&self) -> R<()>;
    fn assert_session(&self) -> impl Future<Output = R<()>> + Send;
    fn read_cloud(&self) -> impl Future<Output = R<String>> + Send;
    fn cloud_equals(&self, left: &str, right: &str) -> bool;
    fn verify_before(&self) -> R<()>;
    fn begin(&self, before: &str, intended: &str) -> R<()>;
    fn write_cloud(&self, data: &str) -> impl Future<Output = R<()>> + Send;
    fn rollback_cloud(&self, before: &str, intended: &str) -> impl Future<Output = R<()>> + Send;
    fn commit(&self) -> R<()>;
    fn verify_after(&self) -> R<()>;
    fn reconcile(&self) -> impl Future<Output = R<()>> + Send;
    fn finish(&self);
}

pub(crate) async fn run<B: Backend>(
    backend: &B,
    before: &str,
    intended: &str,
    auto_backup: bool,
) -> R<()> {
    if auto_backup {
        backend.emergency_backup(before)?;
    }
    backend.game_closed()?;
    backend.assert_session().await?;
    backend.verify_before()?;
    backend.begin(before, intended)?;
    let mut attempted = false;
    let result = async {
        backend.game_closed()?;
        backend.assert_session().await?;
        if !backend.cloud_equals(&backend.read_cloud().await?, before) {
            return Err("As configurações da nuvem mudaram durante a operação".into());
        }
        backend.verify_before()?;
        backend.game_closed()?;
        backend.assert_session().await?;
        if !backend.cloud_equals(before, intended) {
            attempted = true;
            backend.write_cloud(intended).await?;
        }
        backend.assert_session().await?;
        backend.game_closed()?;
        backend.commit()
    }
    .await;
    if let Err(error) = result {
        if attempted {
            // Never initiate recovery writes after the game reopens.
            if let Err(rollback) = backend.game_closed() {
                return Err(format!(
                    "{error}. Recuperação da nuvem bloqueada: {rollback}"
                ));
            }
            if let Err(rollback) = backend.rollback_cloud(before, intended).await {
                return Err(format!("{error}. Recuperação da nuvem falhou: {rollback}"));
            }
        }
        if let Err(recovery) = backend.reconcile().await {
            return Err(format!("{error}. {recovery}"));
        }
        return Err(error);
    }
    // Never clear the journal before both independently verified states agree.
    backend.assert_session().await?;
    backend.game_closed()?;
    if !backend.cloud_equals(&backend.read_cloud().await?, intended) {
        return Err("A nuvem não confirmou o perfil aplicado. Backup preservado.".into());
    }
    backend.verify_after()?;
    backend.reconcile().await?;
    backend.finish();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct Inner {
        cloud: String,
        commit_cloud: Option<String>,
        fail: Option<&'static str>,
        game_calls: u32,
        game_open_after: u32,
        log: Vec<&'static str>,
    }

    struct Fake {
        before: String,
        intended: String,
        inner: Mutex<Inner>,
    }

    impl Fake {
        fn new(before: &str, intended: &str) -> Self {
            Self {
                before: before.into(),
                intended: intended.into(),
                inner: Mutex::new(Inner {
                    cloud: before.into(),
                    commit_cloud: None,
                    fail: None,
                    game_calls: 0,
                    game_open_after: u32::MAX,
                    log: Vec::new(),
                }),
            }
        }
        fn fail_at(self, step: &'static str) -> Self {
            self.inner.lock().unwrap().fail = Some(step);
            self
        }
        fn game_open_after(self, n: u32) -> Self {
            self.inner.lock().unwrap().game_open_after = n;
            self
        }
        fn commit_cloud(self, cloud: &str) -> Self {
            self.inner.lock().unwrap().commit_cloud = Some(cloud.into());
            self
        }
        fn drift(self) -> Self {
            self.inner.lock().unwrap().cloud = "X".into();
            self
        }
        fn log(&self) -> Vec<&'static str> {
            self.inner.lock().unwrap().log.clone()
        }
        fn cloud(&self) -> String {
            self.inner.lock().unwrap().cloud.clone()
        }
        fn step(&self, name: &'static str) -> R<()> {
            let mut inner = self.inner.lock().unwrap();
            inner.log.push(name);
            if inner.fail == Some(name) {
                return Err(format!("{name} falhou"));
            }
            Ok(())
        }
    }

    impl Backend for Fake {
        fn emergency_backup(&self, _: &str) -> R<()> {
            self.step("emergency_backup")
        }
        fn game_closed(&self) -> R<()> {
            let mut inner = self.inner.lock().unwrap();
            inner.log.push("game_closed");
            inner.game_calls += 1;
            if inner.game_calls > inner.game_open_after {
                return Err("O VALORANT está aberto".into());
            }
            Ok(())
        }
        async fn assert_session(&self) -> R<()> {
            self.step("assert_session")
        }
        async fn read_cloud(&self) -> R<String> {
            let mut inner = self.inner.lock().unwrap();
            inner.log.push("read_cloud");
            if inner.fail == Some("read_cloud") {
                return Err("read_cloud falhou".into());
            }
            Ok(inner.cloud.clone())
        }
        fn cloud_equals(&self, left: &str, right: &str) -> bool {
            left == right
        }
        fn verify_before(&self) -> R<()> {
            self.step("verify_before")
        }
        fn begin(&self, _: &str, _: &str) -> R<()> {
            self.step("begin")
        }
        async fn write_cloud(&self, data: &str) -> R<()> {
            let mut inner = self.inner.lock().unwrap();
            inner.log.push("write_cloud");
            if inner.fail == Some("write_cloud") {
                return Err("write_cloud falhou".into());
            }
            inner.cloud = data.to_string();
            Ok(())
        }
        async fn rollback_cloud(&self, before: &str, _: &str) -> R<()> {
            let mut inner = self.inner.lock().unwrap();
            inner.log.push("rollback_cloud");
            if inner.fail == Some("rollback_cloud") {
                return Err("rollback_cloud falhou".into());
            }
            inner.cloud = before.to_string();
            Ok(())
        }
        fn commit(&self) -> R<()> {
            let mut inner = self.inner.lock().unwrap();
            inner.log.push("commit");
            if inner.fail == Some("commit") {
                return Err("commit falhou".into());
            }
            if let Some(cloud) = inner.commit_cloud.clone() {
                inner.cloud = cloud;
            }
            Ok(())
        }
        fn verify_after(&self) -> R<()> {
            self.step("verify_after")
        }
        async fn reconcile(&self) -> R<()> {
            self.step("reconcile")
        }
        fn finish(&self) {
            self.inner.lock().unwrap().log.push("finish");
        }
    }

    fn apply(fake: &Fake, auto_backup: bool) -> R<()> {
        tauri::async_runtime::block_on(run(fake, &fake.before, &fake.intended, auto_backup))
    }

    #[test]
    fn success_applies_and_finishes() {
        let fake = Fake::new("B", "I");
        apply(&fake, true).unwrap();
        let log = fake.log();
        assert!(log.contains(&"emergency_backup"));
        assert!(log.contains(&"write_cloud"));
        assert!(log.contains(&"finish"));
        assert_eq!(fake.cloud(), "I");
    }

    #[test]
    fn no_backup_when_disabled() {
        let fake = Fake::new("B", "I");
        apply(&fake, false).unwrap();
        assert!(!fake.log().contains(&"emergency_backup"));
    }

    #[test]
    fn open_game_blocks_before_write() {
        let fake = Fake::new("B", "I").game_open_after(0);
        let error = apply(&fake, true).unwrap_err();
        assert!(error.contains("VALORANT está aberto"));
        let log = fake.log();
        assert!(!log.contains(&"begin"));
        assert!(!log.contains(&"write_cloud"));
    }

    #[test]
    fn cloud_drift_aborts_before_write() {
        let fake = Fake::new("B", "I").drift();
        let error = apply(&fake, true).unwrap_err();
        assert!(error.contains("mudaram durante a operação"));
        assert!(!fake.log().contains(&"write_cloud"));
    }

    #[test]
    fn write_failure_rolls_back_and_reconciles() {
        let fake = Fake::new("B", "I").fail_at("write_cloud");
        let error = apply(&fake, true).unwrap_err();
        assert!(error.contains("write_cloud falhou"));
        let log = fake.log();
        assert!(log.contains(&"rollback_cloud"));
        assert!(log.contains(&"reconcile"));
        assert!(!log.contains(&"finish"));
        assert_eq!(fake.cloud(), "B");
    }

    #[test]
    fn reopened_game_blocks_rollback() {
        let fake = Fake::new("B", "I")
            .fail_at("write_cloud")
            .game_open_after(3);
        let error = apply(&fake, true).unwrap_err();
        assert!(error.contains("Recuperação da nuvem bloqueada"), "{error}");
        assert!(!fake.log().contains(&"finish"));
    }

    #[test]
    fn unconfirmed_cloud_preserves_backup() {
        let fake = Fake::new("B", "I").commit_cloud("Z");
        let error = apply(&fake, true).unwrap_err();
        assert!(error.contains("não confirmou o perfil"));
        assert!(!fake.log().contains(&"finish"));
    }

    #[test]
    fn verify_before_failure_aborts() {
        let fake = Fake::new("B", "I").fail_at("verify_before");
        assert!(apply(&fake, true).is_err());
        assert!(!fake.log().contains(&"begin"));
    }
}
