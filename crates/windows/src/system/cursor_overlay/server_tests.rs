use super::connect;

#[test]
fn error_pipe_connected_proceeds_with_the_accepted_client() {
    assert_eq!(
        connect::classify(connect::PIPE_CONNECTED),
        connect::Kind::AlreadyConnected
    );
}

#[test]
fn error_no_data_resets_the_pipe_instead_of_stopping_the_listener() {
    assert_eq!(
        connect::classify(connect::NO_DATA),
        connect::Kind::ClientDisconnectedBeforeAccept
    );
}

#[test]
fn other_connect_errors_remain_fatal() {
    assert_eq!(connect::classify(6), connect::Kind::Fatal);
}
